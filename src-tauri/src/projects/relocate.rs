use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

/// Maximum directory depth explored from each drive root. Deeper trees are
/// almost always caches or generated output.
const MAX_DEPTH: usize = 12;

/// Folder names that never hold a user project and only slow the scan down.
/// Matching happens before pruning, so a project with one of these names can
/// still be found; only descending into it is skipped.
const PRUNED: &[&str] = &[
    "windows",
    "program files",
    "program files (x86)",
    "programdata",
    "$recycle.bin",
    "system volume information",
    "recovery",
    "perflogs",
    "msocache",
    "windowsapps",
    "appdata",
    "node_modules",
    "target",
    "vendor",
    "temp",
    "tmp",
    "library",
    "proc",
    "sys",
    "dev",
    "run",
    "snap",
];

fn should_prune(lower: &str) -> bool {
    lower.starts_with('$') || lower.starts_with('.') || PRUNED.contains(&lower)
}

/// Roots to search: fixed and removable drives on Windows, root and mounted
/// volumes elsewhere. Network drives are skipped because an offline share can
/// stall the whole search.
#[cfg(windows)]
pub fn drive_roots() -> Vec<PathBuf> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;

    let mask = unsafe { GetLogicalDrives() };
    let mut removable = Vec::new();
    let mut fixed = Vec::new();
    for index in 0..26u32 {
        if mask & (1 << index) == 0 {
            continue;
        }
        let letter = (b'A' + index as u8) as char;
        let root = format!("{letter}:\\");
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        let kind = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
        if kind == DRIVE_REMOVABLE {
            removable.push(PathBuf::from(root));
        } else if kind == DRIVE_FIXED {
            fixed.push(PathBuf::from(root));
        }
    }
    // Extraíbles primero: suelen ser discos externos que cambiaron de letra.
    removable.extend(fixed);
    removable
}

#[cfg(not(windows))]
pub fn drive_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for mount in ["/", "/Volumes", "/mnt", "/media"] {
        let dir = Path::new(mount);
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if file_type.is_dir() && !file_type.is_symlink() {
                roots.push(entry.path());
            }
        }
    }
    let root = PathBuf::from("/");
    if root.is_dir() && roots.is_empty() {
        roots.push(root);
    }
    roots.sort();
    roots.dedup();
    roots
}

fn normal_components_lower(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().to_lowercase()),
            _ => None,
        })
        .collect()
}

/// How many consecutive parent folders the original and candidate paths share
/// from the end, ignoring drive letters. `C:/Proyectos/app` and `D:/Proyectos/app`
/// share `proyectos`.
fn shared_parent_components(original: &Path, candidate: &Path) -> usize {
    let original = normal_components_lower(original.parent().unwrap_or(Path::new("")));
    let candidate = normal_components_lower(candidate.parent().unwrap_or(Path::new("")));
    original
        .iter()
        .rev()
        .zip(candidate.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}

fn has_git(path: &Path) -> bool {
    path.join(".git").exists()
}

fn has_manifest(path: &Path) -> bool {
    path.join("package.json").is_file()
        || path.join("Cargo.toml").is_file()
        || path.join("pyproject.toml").is_file()
}

/// Higher means a more likely match for the missing project folder.
pub fn score_candidate(original: &Path, candidate: &Path) -> i32 {
    let mut score = shared_parent_components(original, candidate) as i32 * 25;
    if has_git(candidate) {
        score += 20;
    }
    if has_manifest(candidate) {
        score += 10;
    }
    // Prefer shallower matches on ties.
    let depth = normal_components_lower(candidate).len() as i32;
    score - (depth / 4)
}

/// A candidate worth stopping the scan early for: it repeats at least two
/// parent folders, or one parent folder and looks like a real project.
fn is_strong(original: &Path, candidate: &Path) -> bool {
    let shared = shared_parent_components(original, candidate);
    shared >= 2 || (shared >= 1 && (has_git(candidate) || has_manifest(candidate)))
}

/// Picks the best candidate for a missing project. When no candidate has any
/// signal beyond the folder name (shared parents, git, manifest) and there are
/// several equally generic folders, returns `None` instead of guessing.
pub fn choose_candidate(original: &Path, candidates: &[PathBuf]) -> Option<PathBuf> {
    let mut scored: Vec<(i32, &PathBuf)> = candidates
        .iter()
        .map(|candidate| (score_candidate(original, candidate), candidate))
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
    let (score, best) = scored.first().copied()?;
    if score >= 10 || scored.len() == 1 {
        Some(best.clone())
    } else {
        None
    }
}

/// Breadth-first scan of `roots` for folders named after the missing projects.
/// `originals` maps the lowercase folder name to the stored paths of the
/// projects that use it. The scan stops at `budget` or once every name has a
/// strong match, so a folder moved to another drive is usually found without
/// walking whole disks.
pub fn find_directories(
    originals: &HashMap<String, Vec<PathBuf>>,
    roots: &[PathBuf],
    budget: Duration,
) -> HashMap<String, Vec<PathBuf>> {
    let started = Instant::now();
    let mut matches: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let mut strong: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(PathBuf, usize)> = roots
        .iter()
        .filter(|root| root.is_dir())
        .map(|root| (root.clone(), 0))
        .collect();

    let enough = |strong: &HashSet<String>| {
        !originals.is_empty() && originals.keys().all(|key| strong.contains(key))
    };

    'search: while let Some((dir, depth)) = queue.pop_front() {
        if started.elapsed() > budget || enough(&strong) {
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if started.elapsed() > budget || enough(&strong) {
                break 'search;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            if !file_type.is_dir() || file_type.is_symlink() {
                continue;
            }
            let os_name = entry.file_name();
            let Some(name) = os_name.to_str() else {
                continue;
            };
            let lower = name.to_lowercase();
            if let Some(original_paths) = originals.get(&lower) {
                let path = entry.path();
                let list = matches.entry(lower.clone()).or_default();
                if !list.contains(&path) {
                    list.push(path.clone());
                }
                if original_paths
                    .iter()
                    .any(|original| is_strong(original, &path))
                {
                    strong.insert(lower.clone());
                }
            }
            if depth + 1 < MAX_DEPTH && !should_prune(&lower) {
                queue.push_back((entry.path(), depth + 1));
            }
        }
    }

    matches
}

#[cfg(test)]
mod tests {
    use super::*;

    fn originals(name: &str, original: &str) -> HashMap<String, Vec<PathBuf>> {
        HashMap::from([(name.to_string(), vec![PathBuf::from(original)])])
    }

    #[test]
    fn finds_a_folder_across_roots() {
        let disk_a = tempfile::tempdir().unwrap();
        let disk_b = tempfile::tempdir().unwrap();
        let wanted = disk_b.path().join("Proyectos").join("MiApp");
        fs::create_dir_all(&wanted).unwrap();
        fs::create_dir_all(disk_a.path().join("Proyectos").join("Otra")).unwrap();

        let found = find_directories(
            &originals("miapp", "C:/Proyectos/MiApp"),
            &[disk_a.path().to_path_buf(), disk_b.path().to_path_buf()],
            Duration::from_secs(5),
        );

        let candidates = found.get("miapp").unwrap();
        assert!(candidates.iter().any(|path| path.ends_with("MiApp")));
        let picked = choose_candidate(Path::new("C:/Proyectos/MiApp"), candidates).unwrap();
        assert_eq!(picked, wanted);
    }

    #[test]
    fn skips_pruned_directories_when_descending() {
        let root = tempfile::tempdir().unwrap();
        let hidden = root.path().join("node_modules").join("MiApp");
        fs::create_dir_all(&hidden).unwrap();
        fs::create_dir_all(root.path().join("AppData").join("MiApp")).unwrap();

        let found = find_directories(
            &originals("miapp", "C:/MiApp"),
            &[root.path().to_path_buf()],
            Duration::from_secs(5),
        );

        assert!(found.is_empty());
    }

    #[test]
    fn prefers_the_candidate_with_the_same_parent_folders() {
        let root = tempfile::tempdir().unwrap();
        let other = root.path().join("Descargas").join("app");
        let matching = root.path().join("Proyectos").join("app");
        fs::create_dir_all(&other).unwrap();
        fs::create_dir_all(&matching).unwrap();
        fs::create_dir_all(matching.join(".git")).unwrap();

        let candidates = vec![other, matching.clone()];
        let picked = choose_candidate(Path::new("D:/Proyectos/app"), &candidates).unwrap();
        assert_eq!(picked, matching);
    }

    #[test]
    fn ignores_ambiguous_generic_names_but_accepts_a_single_match() {
        let root = tempfile::tempdir().unwrap();
        let a = root.path().join("a").join("app");
        let b = root.path().join("b").join("app");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();

        assert!(choose_candidate(Path::new("C:/app"), &[a.clone(), b]).is_none());
        assert_eq!(choose_candidate(Path::new("C:/app"), &[a.clone()]), Some(a));
    }

    #[test]
    fn matches_names_case_insensitively() {
        let root = tempfile::tempdir().unwrap();
        let wanted = root.path().join("Mis Proyectos").join("MlaGIT");
        fs::create_dir_all(&wanted).unwrap();

        let found = find_directories(
            &originals("mlagit", "C:/Mis Proyectos/MlaGIT"),
            &[root.path().to_path_buf()],
            Duration::from_secs(5),
        );

        assert_eq!(found.get("mlagit").unwrap(), &vec![wanted]);
    }
}
