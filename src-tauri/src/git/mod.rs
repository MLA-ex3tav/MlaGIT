pub mod branches;
pub mod clone;
pub mod commit;
pub mod conflicts;
pub mod diff;
pub mod history;
pub mod remote;
pub mod scan;
pub mod service;
pub mod stage;
pub mod status;
pub mod sync;

pub use clone::{clone_with_url, validate_repo_full_name};
pub use remote::{parse_remote, sanitize_remote};
pub use scan::{canonical_project_path, open_or_init, scan, RepoScan};
pub use service::GitService;
