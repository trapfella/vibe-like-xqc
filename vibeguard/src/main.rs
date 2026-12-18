// vibeguard: finds secrets in a project before it is committed, pushed or shown on stream.
// std only, so the tool itself adds no supply-chain risk. Trapper Of The Year
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const SKIP_DIRS: &[&str] = &[
    ".git",
    "target",
    "node_modules",
    ".venv",
    "venv",
    "__pycache__",
    "Intermediate",
    "Binaries",
    "DerivedDataCache",
    "Saved",
];
const MAX_BYTES: u64 = 5 * 1024 * 1024;
const ALLOW_MARK: &str = "vibeguard:allow";

#[derive(Debug, PartialEq)]
struct Finding {
    line: usize,
    kind: &'static str,
    shown: String,
}

fn tok(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}
fn b64(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '_' | '-' | '.')
}
fn upper_digit(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit()
}

// (kind, prefix, allowed chars after prefix, min length after prefix)
type Rule = (&'static str, &'static str, fn(char) -> bool, usize);
const RULES: &[Rule] = &[
    ("Anthropic API key", "sk-ant-", tok, 20),
    ("OpenAI project key", "sk-proj-", tok, 20),
    ("OpenAI/legacy key", "sk-", tok, 32),
    ("xAI API key", "xai-", tok, 32),
    ("AWS access key id", "AKIA", upper_digit, 16),
    ("AWS temp key id", "ASIA", upper_digit, 16),
    ("GitHub token", "ghp_", tok, 30),
    ("GitHub token", "gho_", tok, 30),
    ("GitHub token", "ghs_", tok, 30),
    ("GitHub fine-grained PAT", "github_pat_", tok, 30),
    ("Google API key", "AIza", tok, 30),
    ("Slack token", "xoxb-", tok, 20),
    ("Slack token", "xoxp-", tok, 20),
    ("Stripe live key", "sk_live_", tok, 16),
    ("Stripe restricted key", "rk_live_", tok, 16),
    ("Hugging Face token", "hf_", tok, 30),
    ("ElevenLabs key", "sk_", tok, 40),
    (
        "Roblox Open Cloud / cookie",
        "_|WARNING:-DO-NOT-SHARE-THIS",
        |c| c != '"' && c != '\'' && !c.is_whitespace(),
        0,
    ),
    (
        "Discord webhook",
        "discord.com/api/webhooks/",
        |c| c.is_ascii_digit(),
        10,
    ),
    (
        "Discord webhook",
        "discordapp.com/api/webhooks/",
        |c| c.is_ascii_digit(),
        10,
    ),
    ("JWT", "eyJ", b64, 40),
];

const KEY_NAMES: &[&str] = &[
    "api_key",
    "apikey",
    "api-key",
    "secret",
    "token",
    "password",
    "passwd",
    "private_key",
    "access_key",
    "client_secret",
    "webhook_key",
];
const PLACEHOLDERS: &[&str] = &[
    "xxx",
    "your",
    "example",
    "changeme",
    "placeholder",
    "<",
    "${",
    "{{",
    "process.env",
    "os.environ",
    "env::var",
    "getenv",
    "dummy",
    "fake",
    "test",
    "redacted",
    "****",
];

fn mask(s: &str) -> String {
    let head: String = s.chars().take(6).collect();
    format!("{head}… ({} chars)", s.chars().count())
}

fn scan_line(line: &str) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if line.contains(ALLOW_MARK) {
        return out;
    }
    let pem_begin = line.contains("-----BEGIN"); // split so this file does not flag itself
    if pem_begin && line.contains("PRIVATE KEY") {
        out.push((
            "Private key block",
            "-----BEGIN … PRIVATE KEY-----".to_string(), // vibeguard:allow (detector code / test fixture)
        ));
    }
    // Byte ranges already reported, so "sk-ant-..." is not reported again as "sk-...".
    let mut seen: Vec<(usize, usize)> = Vec::new();
    let covered = |seen: &[(usize, usize)], at: usize| seen.iter().any(|&(a, b)| at >= a && at < b);
    for &(kind, prefix, ok, min) in RULES {
        let mut from = 0;
        while let Some(rel) = line[from..].find(prefix) {
            let at = from + rel;
            from = at + prefix.len();
            // A token must start at a boundary, so "task-..." never matches "sk-".
            if line[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric())
                || covered(&seen, at)
            {
                continue;
            }
            let body: String = line[from..].chars().take_while(|&c| ok(c)).collect();
            if body.chars().count() >= min.max(1) {
                let end = from + body.len();
                seen.push((at, end));
                out.push((kind, mask(&line[at..end])));
            }
        }
    }
    // Generic `api_key = "long value"` assignments.
    let lower = line.to_ascii_lowercase();
    for name in KEY_NAMES {
        let Some(at) = lower.find(name) else { continue };
        let after = at + name.len();
        let rest =
            line[after..].trim_start_matches(|c: char| c == '"' || c == '\'' || c.is_whitespace());
        let Some(rest) = rest
            .strip_prefix(":=")
            .or_else(|| rest.strip_prefix(['=', ':']))
        else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else {
            continue;
        };
        let val: String = rest[1..].chars().take_while(|&c| c != q).collect();
        let val_at = line.len() - rest.len() + 1;
        let lv = val.to_ascii_lowercase();
        if val.len() >= 16
            && !val.contains(' ')
            && !PLACEHOLDERS.iter().any(|p| lv.contains(p))
            && !covered(&seen, val_at)
        {
            out.push(("Hard-coded secret assignment", mask(&val)));
        }
        break;
    }
    out
}

fn scan_text(text: &str) -> Vec<Finding> {
    text.lines()
        .enumerate()
        .flat_map(|(i, l)| {
            scan_line(l).into_iter().map(move |(kind, shown)| Finding {
                line: i + 1,
                kind,
                shown,
            })
        })
        .collect()
}

fn is_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|&b| b == 0)
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>, errors: &mut usize) {
    let Ok(rd) = fs::read_dir(dir) else {
        eprintln!("cannot read {}", dir.display());
        *errors += 1;
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue; // never follow links out of the project
        }
        if ft.is_dir() {
            let n = e.file_name();
            if !SKIP_DIRS.iter().any(|s| n.to_string_lossy() == *s) {
                walk(&p, files, errors);
            }
        } else if ft.is_file() {
            files.push(p);
        }
    }
}

fn env_file_unignored(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let ignore = fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
    let ignored = ignore
        .lines()
        .map(str::trim)
        .any(|l| l == ".env" || l == ".env*" || l == "*.env" || l == ".env.*" || l == "/.env");
    if ignored {
        return vec![];
    }
    files
        .iter()
        .filter(|p| {
            let n = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            (n == ".env" || n.starts_with(".env."))
                && !n.ends_with(".example")
                && !n.ends_with(".sample")
                && !n.ends_with(".template")
        })
        .cloned()
        .collect()
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        println!("usage: vibeguard <dir-or-file>...\nexit 0 clean, 1 secrets found, 2 error. Add `{ALLOW_MARK}` to a line to accept it.");
        return if args.is_empty() {
            ExitCode::from(2)
        } else {
            ExitCode::SUCCESS
        };
    }
    let (mut found, mut errors, mut scanned) = (0usize, 0usize, 0usize);
    for a in &args {
        let root = Path::new(a);
        let mut files = Vec::new();
        if root.is_dir() {
            walk(root, &mut files, &mut errors);
            for p in env_file_unignored(root, &files) {
                println!(
                    "{}: .env file is not in .gitignore — it will be committed",
                    p.display()
                );
                found += 1;
            }
        } else if root.is_file() {
            files.push(root.to_path_buf());
        } else {
            eprintln!("not found: {a}");
            errors += 1;
            continue;
        }
        for f in files {
            if fs::metadata(&f)
                .map(|m| m.len() > MAX_BYTES)
                .unwrap_or(true)
            {
                continue;
            }
            let mut bytes = Vec::new();
            if fs::File::open(&f)
                .and_then(|mut h| h.read_to_end(&mut bytes))
                .is_err()
            {
                eprintln!("cannot read {}", f.display());
                errors += 1;
                continue;
            }
            if is_binary(&bytes) {
                continue;
            }
            scanned += 1;
            for x in scan_text(&String::from_utf8_lossy(&bytes)) {
                println!("{}:{}: {}: {}", f.display(), x.line, x.kind, x.shown);
                found += 1;
            }
        }
    }
    eprintln!("vibeguard: {scanned} text files scanned, {found} finding(s), {errors} error(s)");
    if errors > 0 {
        ExitCode::from(2)
    } else if found > 0 {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(s: &str) -> Vec<&'static str> {
        scan_line(s).into_iter().map(|(k, _)| k).collect()
    }

    #[test]
    fn finds_real_shaped_keys() {
        assert_eq!(
            kinds("KEY=sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123"), // vibeguard:allow (detector code / test fixture)
            vec!["Anthropic API key"]
        );
        assert_eq!(
            kinds("aws = AKIAABCDEFGHIJKLMNOP"), // vibeguard:allow (detector code / test fixture)
            vec!["AWS access key id"]
        );
        assert_eq!(
            kinds("url='https://discord.com/api/webhooks/123456789012/abc'"), // vibeguard:allow (detector code / test fixture)
            vec!["Discord webhook"]
        );
        assert_eq!(
            kinds("-----BEGIN RSA PRIVATE KEY-----"), // vibeguard:allow (detector code / test fixture)
            vec!["Private key block"]
        );
        assert_eq!(
            kinds(r#"local api_key = "Zk29dk3LmQp0aXc7Rr""#), // vibeguard:allow (detector code / test fixture)
            vec!["Hard-coded secret assignment"]
        );
    }

    #[test]
    fn one_finding_per_token() {
        // sk-ant- and sk- both match; only the specific one is kept.
        assert_eq!(
            kinds("sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789ABCD").len(), // vibeguard:allow (detector code / test fixture)
            1
        );
    }

    #[test]
    fn ignores_lookalikes_and_placeholders() {
        assert!(kinds("task-runner-abcdefghijklmnopqrstuvwxyz0123456789").is_empty());
        assert!(kinds(r#"api_key = "your-api-key-goes-here""#).is_empty());
        assert!(kinds(r#"token = process.env.TOKEN_VALUE_FROM_ENV"#).is_empty());
        assert!(kinds("sk-short").is_empty());
        assert!(kinds("sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123 // vibeguard:allow").is_empty());
    }

    #[test]
    fn line_numbers_and_masking() {
        let f = scan_text("ok\nxai-abcdefghijklmnopqrstuvwxyz0123456789\n");
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].line, 2);
        assert!(
            !f[0].shown.contains("abcdefghij"),
            "secret must be masked: {}",
            f[0].shown
        );
    }

    #[test]
    fn non_ascii_does_not_panic() {
        assert!(kinds("õäöü sk-ä token=„x“ 🙂").is_empty());
    }
}
