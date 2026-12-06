pub mod remote;
pub mod scan;

pub use remote::parse_remote;
pub use scan::{canonical_project_path, open_or_init, scan, RepoScan};
