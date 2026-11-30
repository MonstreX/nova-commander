//! far2l's rules of the location menu, kept here while `platform` only reads the system (review of the
//! Linux implementation E13): its exceptions (`DriveExceptions`, the settings' `locationMenu.exceptions`:
//! `;`-separated masks of the mount points left out, `/proc`, `/sys`, ..., matched as its
//! `MatchWildcardICE`), and what a line of its `favorites` file says (`Mounts::Enum::AddFavorites`: the
//! path, the second column, the third, apart by tabs; one part the path alone, two the path and the
//! third column; empty parts skipped).

use crate::platform::volumes::{FavoritePlace, MountPoint};

/// The mounts the menu lists: the system's less far2l's exceptions (never asked for their room).
pub(super) fn mounts(shown: &super::drives::MountColumns) -> Vec<MountPoint> {
    crate::platform::volumes::mount_points(&|path| !excepted(&shown.exceptions, path))
}

/// The places of the `favorites` file `file` (none without one).
pub(super) fn favorites(file: Option<&std::path::Path>) -> Vec<FavoritePlace> {
    let lines = file.map_or_else(Vec::new, crate::platform::volumes::favorite_lines);
    lines
        .iter()
        .filter_map(|line| favorite_place(line))
        .collect()
}

/// A line of the `favorites` file (expanded) as a place; none for a line with no path.
pub(super) fn favorite_place(line: &str) -> Option<FavoritePlace> {
    let parts: Vec<&str> = line.split('\t').filter(|part| !part.is_empty()).collect();
    let path = parts.first()?;
    // far2l's: the third column the last part, the second the next to the path when three.
    let column = |at: usize, wanted: bool| {
        let part = parts.get(at).filter(|_| wanted);
        part.map_or_else(String::new, |part| (*part).to_string())
    };
    Some(FavoritePlace {
        path: (*path).to_string(),
        column2: column(1, parts.len() > 2),
        column3: column(parts.len() - 1, parts.len() > 1),
    })
}

/// Whether the mount point `path` is one of `exceptions`' masks.
pub(super) fn excepted(exceptions: &str, path: &str) -> bool {
    (exceptions.split(';'))
        .map(str::trim)
        .filter(|mask| !mask.is_empty())
        .any(|mask| matches(mask, path))
}

/// far2l's `MatchWildcardICE`: `*` any run, `?` one character, case ignored.
fn matches(mask: &str, text: &str) -> bool {
    let mask: Vec<char> = mask.to_lowercase().chars().collect();
    let text: Vec<char> = text.to_lowercase().chars().collect();
    let (mut m, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match mask.get(m) {
            Some('*') => {
                star = Some((m, t));
                m += 1;
            }
            Some(ch) if *ch == '?' || *ch == text[t] => {
                m += 1;
                t += 1;
            }
            _ => match star {
                Some((star_m, star_t)) => {
                    m = star_m + 1;
                    t = star_t + 1;
                    star = Some((star_m, star_t + 1));
                }
                None => return false,
            },
        }
    }
    mask[m..].iter().all(|ch| *ch == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    /// far2l's `DriveExceptions` default (the settings' `locationMenu.exceptions`).
    const EXCEPTIONS: &str = "/System*;/proc;/proc/*;/sys;/sys/*;/dev;/dev/*;/run;/run/*;/tmp;/snap;\
                              /snap/*;/private;/private/*;/var/lib/lxcfs;/var/snap/*;/var/spool/cron;/tmp/.*";

    #[test]
    fn far2l_s_exceptions_leave_out_the_system_s_mounts() {
        let paths = [
            "/",
            "/proc",
            "/sys",
            "/run/user/1000",
            "/media/my disk",
            "/mnt/share",
            "/tmp",
        ];
        let kept: Vec<&str> = (paths.into_iter())
            .filter(|path| !excepted(EXCEPTIONS, path))
            .collect();
        assert_eq!(kept, ["/", "/media/my disk", "/mnt/share"]);
        let own: Vec<&str> = (paths.into_iter())
            .filter(|path| !excepted(" /media/* ; ;/MNT/share", path))
            .collect();
        assert_eq!(
            own,
            ["/", "/proc", "/sys", "/run/user/1000", "/tmp"],
            "the user's own"
        );
    }

    fn place(path: &str, column2: &str, column3: &str) -> FavoritePlace {
        FavoritePlace {
            path: path.to_string(),
            column2: column2.to_string(),
            column3: column3.to_string(),
        }
    }

    #[test]
    fn a_favourite_s_line_is_a_place_as_far2l_reads_it() {
        let read = |line: &str| favorite_place(line).unwrap();
        assert_eq!(
            read("/home/me/work\tWork"),
            place("/home/me/work", "", "Work")
        );
        assert_eq!(read("-\tServers"), place("-", "", "Servers"));
        assert_eq!(read("/data\tsize\tdisk\t"), place("/data", "size", "disk"));
        assert_eq!(read("/srv/b"), place("/srv/b", "", ""));
        assert_eq!(read("/x\t\t\tlast"), place("/x", "", "last"));
        assert_eq!(favorite_place("\t\t"), None);
    }

    #[test]
    fn masks_match_as_far2ls() {
        assert!(matches("/proc/*", "/proc/sys/fs/binfmt_misc"));
        assert!(matches("/System*", "/system/Volumes"));
        assert!(matches("/tmp/.*", "/tmp/.X11-unix"));
        assert!(!matches("/tmp", "/tmpfs"));
        assert!(!matches("/proc/*", "/procs"));
    }
}
