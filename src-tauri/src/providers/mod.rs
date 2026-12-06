pub mod api;
pub mod cloudflare;
pub mod detect;
pub mod firebase;
pub mod fly;
pub mod netlify;
pub mod service;
pub mod supabase;
pub mod vercel;

pub use api::{
    provider_for, DeploySnapshot, ProviderAccount, ProviderLink, ProviderProject, ResolvedTarget,
};
pub use service::ProviderService;

pub use cloudflare::Cloudflare;
pub use detect::{config_files, detect_all, Confidence, Detection, Detector};
pub use firebase::Firebase;
pub use fly::Fly;
pub use netlify::Netlify;
pub use supabase::Supabase;
pub use vercel::Vercel;

/// Every detector, in stable preference order.
pub fn registry() -> Vec<Box<dyn Detector>> {
    vec![
        Box::new(Vercel),
        Box::new(Firebase),
        Box::new(Netlify),
        Box::new(Cloudflare),
        Box::new(Supabase),
        Box::new(Fly),
    ]
}

#[cfg(test)]
pub(crate) mod test_support {
    use crate::domain::project::GithubRepoRef;
    use crate::git::RepoScan;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    pub fn scan_with(files: &[(&str, &str)]) -> RepoScan {
        RepoScan {
            root: PathBuf::from("C:/demo"),
            remote_url: Some("https://github.com/mla/demo.git".to_string()),
            github: Some(GithubRepoRef {
                owner: "mla".to_string(),
                repo: "demo".to_string(),
            }),
            default_branch: Some("main".to_string()),
            files: files
                .iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .collect::<BTreeMap<_, _>>(),
        }
    }
}
