//! Cross-platform URL validation and safe external launching shared by demo and live inbox.

pub fn is_safe_external_url(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    let Some(rest) = rest else {
        return false;
    };
    !rest.is_empty()
        && !url
            .bytes()
            .any(|b| b.is_ascii_control() || b.is_ascii_whitespace())
}

pub fn open_external_url(url: &str) -> bool {
    if !is_safe_external_url(url) {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(url)
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .is_ok()
    }
    #[cfg(target_os = "windows")]
    {
        // Invoke ShellExecute directly via url.dll instead of cmd.exe /C start
        // so shell metacharacters (&, |, ^, %VAR%) in valid URLs are never executed.
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
            .is_ok()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = url;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn external_url_validation_rejects_control_chars_and_non_http() {
        assert!(is_safe_external_url("https://example.com/path?a=1&b=2"));
        assert!(is_safe_external_url("http://example.com"));
        assert!(!is_safe_external_url("https://"));
        assert!(!is_safe_external_url("file:///etc/passwd"));
        assert!(!is_safe_external_url("javascript:alert(1)"));
        assert!(!is_safe_external_url("https://example.com/\ncalc"));
        assert!(!is_safe_external_url("https://example.com/ bad"));
        assert!(!is_safe_external_url("https://example.com/\0"));
    }
}
