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
