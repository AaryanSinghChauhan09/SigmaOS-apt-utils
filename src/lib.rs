//! SigmaOS-apt-utils — apt preferences/pinning rule parser.
//!
//! SigmaOS-native component's `apt-utils` family and `/etc/apt/preferences`:
//! parses pinning stanzas (`Package`, `Pin`, `Pin-Priority`) that control
//! which candidate version apt selects — the mechanism half of version
//! selection policy. Stanzas are deb822-like, blank-line separated.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

/// Errors raised by this component.
#[derive(Debug, thiserror::Error)]
pub enum ComponentError {
    /// A stanza was missing a required field.
    #[error("stanza missing field: {0}")]
    MissingField(&'static str),
}

/// Result alias for component operations.
pub type ComponentResult<T> = Result<T, ComponentError>;

/// What a `Pin:` expression targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinTarget {
    /// `release ...` — match release fields (`a=`, `o=`, `v=`, `c=`, `n=`,
    /// `l=`, `t=` key=value pairs, all must match).
    Release(Vec<(String, String)>),
    /// `version <glob>` — match the candidate version string (`*`/`?` glob).
    Version(String),
    /// `origin <host>` — match the archive site's hostname.
    Origin(String),
    /// Unrecognised pin form — never matches.
    Other(String),
}

impl PinTarget {
    /// Parse a `Pin:` value into a target.
    pub fn parse(pin: &str) -> Self {
        let pin = pin.trim();
        if let Some(rest) = pin.strip_prefix("release") {
            let mut fields = Vec::new();
            for tok in rest.split_whitespace() {
                if let Some((k, v)) = tok.split_once('=') {
                    fields.push((k.to_string(), v.to_string()));
                }
            }
            PinTarget::Release(fields)
        } else if let Some(rest) = pin.strip_prefix("version") {
            PinTarget::Version(rest.trim().to_string())
        } else if let Some(rest) = pin.strip_prefix("origin") {
            PinTarget::Origin(rest.trim().to_string())
        } else {
            PinTarget::Other(pin.to_string())
        }
    }

    /// Whether this target matches a candidate described by `version`,
    /// `origin_host`, and `release` fields (lowercase key→value, e.g.
    /// `a=stable`, `o=Debian`, `v=12`, `c=stable`, `n=sid`, `l=Debian`).
    pub fn matches(&self, version: &str, origin_host: &str, release: &[(String, String)]) -> bool {
        match self {
            PinTarget::Release(fields) => fields.iter().all(|(k, v)| {
                release
                    .iter()
                    .any(|(rk, rv)| rk == k && rv.eq_ignore_ascii_case(v))
            }),
            PinTarget::Version(glob) => glob_match(glob, version),
            PinTarget::Origin(host) => host.eq_ignore_ascii_case(origin_host),
            PinTarget::Other(_) => false,
        }
    }
}

/// One pinning rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// Package glob this rule applies to (e.g. `*`, `bash`, `linux-image-*`).
    /// May hold several space-separated globs (real `Package:` is a list).
    pub package: String,
    /// Pin expression (e.g. `release a=stable`, `version 1.2*`, `origin X`).
    pub pin: String,
    /// Priority integer (higher wins; negative forbids).
    pub priority: i32,
}

impl Pin {
    /// Parsed form of `pin`.
    pub fn target(&self) -> PinTarget {
        PinTarget::parse(&self.pin)
    }

    /// Whether `version`/`origin_host`/`release` satisfy this rule's pin.
    pub fn matches_candidate(
        &self,
        version: &str,
        origin_host: &str,
        release: &[(String, String)],
    ) -> bool {
        self.target().matches(version, origin_host, release)
    }
}

/// Parsed preferences file: ordered list of pin rules.
#[derive(Debug, Default)]
pub struct Preferences {
    rules: Vec<Pin>,
}

impl Preferences {
    /// Empty preferences.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse `/etc/apt/preferences` text.
    // `flush!` resets stanza state; clippy flags the resets as unread at
    // expansion sites that immediately reassign — they are required.
    #[allow(unused_assignments)]
    pub fn parse(input: &str) -> ComponentResult<Self> {
        let mut prefs = Preferences::new();
        let mut pkg = String::new();
        let mut pin = String::new();
        let mut prio: Option<i32> = None;
        let mut have = false;

        macro_rules! flush {
            () => {
                if have {
                    if pkg.is_empty() {
                        return Err(ComponentError::MissingField("Package"));
                    }
                    if pin.is_empty() {
                        return Err(ComponentError::MissingField("Pin"));
                    }
                    let p = prio.unwrap_or(500);
                    prefs.rules.push(Pin {
                        package: pkg.clone(),
                        pin: pin.clone(),
                        priority: p,
                    });
                }
                pkg.clear();
                pin.clear();
                prio = None;
                have = false;
            };
        }

        for raw in input.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                flush!();
                continue;
            }
            let Some((k, v)) = line.split_once(':') else {
                continue;
            };
            match k.trim() {
                "Package" => {
                    pkg = v.trim().to_string();
                    have = true;
                }
                "Pin" => {
                    pin = v.trim().to_string();
                }
                "Pin-Priority" => {
                    prio = v.trim().parse().ok();
                }
                _ => {}
            }
        }
        flush!();
        Ok(prefs)
    }

    /// All rules in file order.
    pub fn rules(&self) -> &[Pin] {
        &self.rules
    }

    /// Whether `package` name matches a rule's `Package` glob list.
    /// Supports `*`/`?` wildcards, exact names, and space-separated
    /// multi-glob fields (real `Package:` accepts a list).
    pub fn matches(rule_pkg: &str, name: &str) -> bool {
        rule_pkg.split_whitespace().any(|g| glob_match(g, name))
    }

    /// Rules applicable to `package`, in file order.
    pub fn for_package(&self, package: &str) -> Vec<&Pin> {
        self.rules
            .iter()
            .filter(|r| Self::matches(&r.package, package))
            .collect()
    }

    /// The highest-priority rule for `package`, if any.
    pub fn best_for(&self, package: &str) -> Option<&Pin> {
        self.for_package(package)
            .into_iter()
            .max_by_key(|r| r.priority)
    }

    /// Pin priority for a specific candidate — the max priority among
    /// rules that match both the package and the candidate's
    /// version/origin/release fields. This is how apt assigns each
    /// candidate its pin priority.
    pub fn priority_for(
        &self,
        package: &str,
        version: &str,
        origin_host: &str,
        release: &[(String, String)],
    ) -> Option<i32> {
        self.for_package(package)
            .into_iter()
            .filter(|r| r.matches_candidate(version, origin_host, release))
            .map(|r| r.priority)
            .max()
    }

    /// Number of rules.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether empty.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

/// Glob matcher supporting `*` (any run) and `?` (one char) — same
/// semantics as apt's `Package:`/version globs.
fn glob_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (usize::MAX, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = pi;
            star_t = ti;
            pi += 1;
        } else if star_p != usize::MAX {
            pi = star_p + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFS: &str = "Package: *\nPin: release a=stable\nPin-Priority: 500\n\nPackage: bash\nPin: version 5.2*\nPin-Priority: 990\n\nPackage: linux-image-*\nPin: release n=sid\nPin-Priority: -1\n";

    #[test]
    fn parses_pin_stanzas() {
        let p = Preferences::parse(PREFS).unwrap();
        assert_eq!(p.len(), 3);
        assert_eq!(p.rules()[0].package, "*");
        assert_eq!(p.rules()[0].pin, "release a=stable");
        assert_eq!(p.rules()[0].priority, 500);
        assert_eq!(p.rules()[1].priority, 990);
    }

    #[test]
    fn glob_matching() {
        assert!(Preferences::matches("*", "anything"));
        assert!(Preferences::matches("bash", "bash"));
        assert!(!Preferences::matches("bash", "zsh"));
        assert!(Preferences::matches("linux-image-*", "linux-image-6.1"));
        assert!(!Preferences::matches("linux-image-*", "kernel"));
    }

    #[test]
    fn for_package_and_best() {
        let p = Preferences::parse(PREFS).unwrap();
        let bash = p.for_package("bash");
        assert_eq!(bash.len(), 2); // * and bash
        let best = p.best_for("bash").unwrap();
        assert_eq!(best.priority, 990); // version pin beats release pin
    }

    #[test]
    fn comments_and_blanks() {
        let p = Preferences::parse("# comment\n\nPackage: x\nPin: p\nPin-Priority: 100\n").unwrap();
        assert_eq!(p.len(), 1);
    }

    #[test]
    fn empty_ok() {
        assert!(Preferences::parse("").unwrap().is_empty());
    }

    #[test]
    fn pin_targets() {
        let rel = PinTarget::parse("release a=stable v=12");
        let fields = vec![
            ("a".into(), "stable".into()),
            ("v".into(), "12".into()),
            ("o".into(), "Debian".into()),
        ];
        assert!(rel.matches("9.9", "deb.debian.org", &fields));
        // missing v=13 → no match
        let fields2 = vec![("a".into(), "stable".into()), ("v".into(), "13".into())];
        assert!(!rel.matches("9.9", "x", &fields2));

        let ver = PinTarget::parse("version 5.2*");
        assert!(ver.matches("5.2.15-2", "", &[]));
        assert!(!ver.matches("6.0-1", "", &[]));

        let org = PinTarget::parse("origin deb.debian.org");
        assert!(org.matches("1.0", "Deb.Debian.ORG", &[]));
        assert!(!org.matches("1.0", "other.host", &[]));
    }

    #[test]
    fn priority_for_candidate() {
        let p = Preferences::parse(
            "Package: *\nPin: release a=stable\nPin-Priority: 500\n\n\
             Package: bash\nPin: version 5.2*\nPin-Priority: 990\n\n\
             Package: bash\nPin: release a=sid\nPin-Priority: -1\n",
        )
        .unwrap();
        let stable = vec![("a".into(), "stable".into())];
        let sid = vec![("a".into(), "sid".into())];
        // bash 5.2 on stable: version pin 990 wins over release 500
        assert_eq!(p.priority_for("bash", "5.2.15-2", "h", &stable), Some(990));
        // bash on sid: forbidden pin matches, 990 doesn't (version ok but
        // release pin -1 also matches → max is 990? No: version pin 990
        // matches any release, so priority = max(990, -1) = 990)
        assert_eq!(p.priority_for("bash", "5.2.15-2", "h", &sid), Some(990));
        // bash 6.0 on sid: only release -1 matches
        assert_eq!(p.priority_for("bash", "6.0-1", "h", &sid), Some(-1));
        // vim on stable: only the * release pin
        assert_eq!(p.priority_for("vim", "1.0", "h", &stable), Some(500));
        // no candidate match at all → None
        let empty = vec![("a".into(), "experimental".into())];
        // * pin requires a=stable → doesn't match; bash pins need version
        // 5.2* or a=sid → none match
        assert_eq!(p.priority_for("vim", "1.0", "h", &empty), None);
    }

    #[test]
    fn package_list_globs() {
        let p = Preferences::parse(
            "Package: bash zsh *utils\nPin: release a=stable\nPin-Priority: 100\n",
        )
        .unwrap();
        assert_eq!(p.for_package("bash").len(), 1);
        assert_eq!(p.for_package("zsh").len(), 1);
        assert_eq!(p.for_package("foo-utils").len(), 1);
        assert!(p.for_package("curl").is_empty());
    }
}
