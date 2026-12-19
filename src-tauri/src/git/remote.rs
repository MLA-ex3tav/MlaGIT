use crate::domain::project::GithubRepoRef;

const HOST: &str = "github.com";

/// Removes userinfo (which may embed a token) from HTTP(S) remotes before the
/// URL is stored or displayed.
pub fn sanitize_remote(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        if let Some((userinfo, host_and_path)) = rest.split_once('@') {
            if !userinfo.contains('/') {
                return format!("{scheme}://{host_and_path}");
            }
        }
    }
    url.to_string()
}

/// Parses every GitHub remote form we accept (HTTPS, SCP-like, SSH) into
/// `owner/repo`. Returns `None` for non-GitHub or malformed URLs so callers
/// never link a project to the wrong repository.
pub fn parse_remote(url: &str) -> Option<GithubRepoRef> {
    let trimmed = url.trim().trim_end_matches('/');

    let path = if let Some(rest) = trimmed
        .strip_prefix("git@github.com:")
        .or_else(|| trimmed.strip_prefix("git@GitHub.com:"))
    {
        rest.to_string()
    } else if let Some(rest) = trimmed.strip_prefix("ssh://") {
        ssh_path(rest)?
    } else if let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
    {
        http_path(rest)?
    } else {
        return None;
    };

    split_owner_repo(&path)
}

/// Acepta lo que el usuario pega desde GitHub: URL completa (con o sin `.git`,
/// con rutas como `/tree/main`), `git@github.com:owner/repo`, `github.com/owner/repo`
/// o el atajo `owner/repo`. Devuelve `owner/repo` o `None` si no es de GitHub.
pub fn parse_github_link(input: &str) -> Option<GithubRepoRef> {
    let cleaned = input.trim().split(['?', '#']).next().unwrap_or("").trim();
    if cleaned.is_empty() {
        return None;
    }
    if let Some(parsed) = parse_remote(cleaned) {
        return Some(parsed);
    }
    let path = github_link_path(cleaned)?;
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    let owner = parts.next()?;
    let repo = parts.next()?;
    if owner == "." || owner == ".." || repo == "." || repo == ".." {
        return None;
    }
    split_owner_repo(&format!("{owner}/{repo}"))
}

fn github_link_path(input: &str) -> Option<String> {
    let cleaned = input.split(['?', '#']).next()?.trim();
    if let Some(rest) = cleaned
        .strip_prefix("git@github.com:")
        .or_else(|| cleaned.strip_prefix("git@GitHub.com:"))
    {
        return Some(rest.to_string());
    }
    if let Some(rest) = cleaned.strip_prefix("ssh://") {
        let without_user = rest.split_once('@').map(|(_, tail)| tail).unwrap_or(rest);
        let (host, path) = without_user.split_once('/')?;
        let host = host.split(':').next().unwrap_or(host);
        return host.eq_ignore_ascii_case(HOST).then(|| path.to_string());
    }
    if let Some(rest) = cleaned
        .strip_prefix("https://")
        .or_else(|| cleaned.strip_prefix("http://"))
    {
        let without_user = rest.split_once('@').map(|(_, tail)| tail).unwrap_or(rest);
        let (host, path) = without_user.split_once('/')?;
        let host = host.split(':').next().unwrap_or(host);
        return host.eq_ignore_ascii_case(HOST).then(|| path.to_string());
    }
    if let Some(rest) = cleaned
        .strip_prefix("github.com/")
        .or_else(|| cleaned.strip_prefix("www.github.com/"))
        .or_else(|| cleaned.strip_prefix("GitHub.com/"))
    {
        return Some(rest.to_string());
    }
    if cleaned.contains("://") {
        return None;
    }
    Some(cleaned.to_string())
}

fn ssh_path(rest: &str) -> Option<String> {
    // ssh://git@github.com/owner/repo.git or ssh://git@github.com:22/owner/repo.git
    let without_user = rest.split_once('@').map(|(_, tail)| tail).unwrap_or(rest);
    let (host, path) = without_user.split_once('/')?;
    let host = host.split(':').next().unwrap_or(host);
    if !host.eq_ignore_ascii_case(HOST) {
        return None;
    }
    Some(path.to_string())
}

fn http_path(rest: &str) -> Option<String> {
    let (host, path) = rest.split_once('/')?;
    let host = host.split(':').next().unwrap_or(host);
    if !host.eq_ignore_ascii_case(HOST) {
        return None;
    }
    Some(path.to_string())
}

fn split_owner_repo(path: &str) -> Option<GithubRepoRef> {
    let cleaned = path.trim_matches('/');
    let without_git = cleaned
        .strip_suffix(".git")
        .or_else(|| cleaned.strip_suffix(".GIT"))
        .unwrap_or(cleaned);
    let (owner, repo) = without_git.split_once('/')?;
    if owner.is_empty()
        || repo.is_empty()
        || owner == "."
        || owner == ".."
        || repo == "."
        || repo == ".."
        || repo.contains('/')
        || owner.contains(char::is_whitespace)
        || repo.contains(char::is_whitespace)
    {
        return None;
    }
    Some(GithubRepoRef {
        owner: owner.to_string(),
        repo: repo.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_github_remote_forms() {
        for url in [
            "https://github.com/Mla-Ex/r.git",
            "https://github.com/Mla-Ex/r",
            "https://github.com/Mla-Ex/r/",
            "git@github.com:Mla-Ex/r.git",
            "ssh://git@github.com/Mla-Ex/r.git",
            "ssh://git@github.com:22/Mla-Ex/r.git",
            "https://GitHub.com/Mla-Ex/r.git",
            "  https://github.com/Mla-Ex/r.git  ",
        ] {
            let parsed = parse_remote(url).unwrap_or_else(|| panic!("falló: {url}"));
            assert_eq!(
                (parsed.owner.as_str(), parsed.repo.as_str()),
                ("Mla-Ex", "r"),
                "url: {url}"
            );
        }
    }

    #[test]
    fn rejects_non_github_and_malformed_remotes() {
        for url in [
            "git@gitlab.com:o/r.git",
            "https://bitbucket.org/o/r.git",
            "https://github.com/o",
            "https://github.com/o/r/tree/main",
            "https://github.com/o/",
            "github.com/o/r",
            "file:///C:/repo",
            "",
        ] {
            assert!(parse_remote(url).is_none(), "debió rechazar: {url}");
        }
    }

    #[test]
    fn parses_pasted_github_links_and_short_names() {
        for input in [
            "https://github.com/Mla-Ex/r",
            "https://github.com/Mla-Ex/r.git",
            "https://github.com/Mla-Ex/r/",
            "https://github.com/Mla-Ex/r/tree/main",
            "https://github.com/Mla-Ex/r/blob/main/README.md",
            "https://github.com/Mla-Ex/r?tab=readme-ov-file",
            "github.com/Mla-Ex/r",
            "git@github.com:Mla-Ex/r.git",
            "Mla-Ex/r",
            "  https://GitHub.com/Mla-Ex/r.git  ",
        ] {
            let parsed = parse_github_link(input).unwrap_or_else(|| panic!("falló: {input}"));
            assert_eq!(parsed.full_name(), "Mla-Ex/r", "input: {input}");
        }
        for input in [
            "",
            "sin-slash",
            "https://gitlab.com/o/r",
            "https://github.com/o",
            "https://github.com/../r",
        ] {
            assert!(parse_github_link(input).is_none(), "debió rechazar: {input}");
        }
    }

    #[test]
    fn strips_git_suffix_case_insensitively() {
        assert_eq!(parse_remote("https://github.com/a/b.GIT").unwrap().repo, "b");
    }

    #[test]
    fn sanitizes_credentials_from_remote_url() {
        let cleaned = sanitize_remote("https://x-access-token:ghp_secret@github.com/a/b.git");
        assert_eq!(cleaned, "https://github.com/a/b.git");
        assert!(!cleaned.contains("ghp_"));
        assert_eq!(parse_remote(&cleaned).unwrap().full_name(), "a/b");

        assert_eq!(
            sanitize_remote("https://github.com/a/b.git"),
            "https://github.com/a/b.git"
        );
        assert_eq!(
            sanitize_remote("git@github.com:a/b.git"),
            "git@github.com:a/b.git"
        );
    }
}
