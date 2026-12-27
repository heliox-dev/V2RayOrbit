#[derive(Debug, PartialEq)]
pub struct Versions {
    pub recipe: String,
    pub ipk: String,
    pub apk: String,
}

fn number(s: &str) -> bool {
    !s.is_empty() && (s == "0" || !s.starts_with('0')) && s.bytes().all(|b| b.is_ascii_digit())
}

pub fn versions(version: &str) -> Result<Versions, &'static str> {
    let (base, suffix) = match version.split_once('-') {
        Some((base, pre)) => {
            let (phase, seq) = pre
                .split_once('.')
                .ok_or("expected a numbered prerelease")?;
            if !matches!(phase, "alpha" | "beta" | "rc") || !number(seq) {
                return Err("unsupported prerelease");
            }
            (base, format!("{phase}{seq}"))
        }
        None => (version, String::new()),
    };
    if base.split('.').count() != 3 || !base.split('.').all(number) {
        return Err("expected a numeric major.minor.patch version");
    }
    let render = |separator: &str| {
        if suffix.is_empty() {
            base.to_owned()
        } else {
            format!("{base}{separator}{suffix}")
        }
    };
    Ok(Versions {
        recipe: render("$(if $(CONFIG_USE_APK),_,~)"),
        ipk: format!("{}-1", render("~")),
        apk: format!("{}-r1", render("_")),
    })
}
