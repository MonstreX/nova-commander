//! Linux (ADR-0017, S7): the system's own calls where the port has got to (`rustix`, `libc` for what it
//! lacks: ADR-0029); everything else is still the stubs of `other`, taken whole and replaced subsystem
//! by subsystem (a stub replaced here is `cfg(not(target_os = "linux"))` there).

pub use super::other::*;

mod accounts;
mod clipboard;
mod code_page_tables;
mod code_pages;
mod copy;
mod elevation;
mod favorites;
mod files;
mod fuzzy;
mod fuzzy_table;
mod http;
mod input;
mod library;
mod locale;
mod metadata;
mod mounts;
mod names;
mod pinned;
mod places;
mod process;
mod processes;
mod properties;
mod screen_picture;
mod terminal_start;
mod text;
mod trash;
mod variables;
mod video_mode;
mod volumes;
mod watch;

pub use clipboard::{
    choose_clipboard_ahead, clipboard_is_column, clipboard_text, set_clipboard_column_text,
    set_clipboard_files, set_clipboard_picture, set_clipboard_text,
};
pub use code_pages::{
    ansi_code_page, decode_page, encode_page, installed_code_pages, oem_code_page,
};
/// Linux has no file system encryption a copy could lose (Windows' EFS): the copy is the copy.
pub use copy::copy_file as copy_file_decrypting;
pub use copy::{
    copy_file, loses_encryption, move_file, open_past_cache, replace_file, set_read_only,
};
pub use elevation::{
    HelperProcess, PipeListener, PipeStream, askpass_socket, can_elevate, connect_pipe,
    decode_path, encode_path, is_administrator, needs_rights, new_pipe_name, run_askpass,
    set_password_asker, start_helper,
};
pub use favorites::favorite_lines;
pub use files::{
    attributes, change_time, exists_like, file_identity, first_file_like, is_mount_point,
    name_count, open_file_identity, owner_names, read_directory,
};
pub use fuzzy::fuzzy_fold;
pub use http::http_get;
pub use input::{
    READS_CONSOLE, begin_console_input, end_console_input, read_console, set_console_mouse,
    terminal_answers,
};
pub use library::Library;
pub use locale::{date_format, digit_groups, number_format};
pub use metadata::{
    apply_kept, copy_folder_attributes, copy_link, make_link, read_security, reset_security,
};
pub use mounts::{LOCATION_MENU, cluster_size, mount_points, mount_root, unmount_line};
pub use names::{compare_names, compare_wide_names};
pub use pinned::{create_dir, held, modify_link, remove_empty_dir, remove_file};
pub use places::{READS_REGISTRY, SPECIAL_FOLDERS, registry_text, special_folder};
#[cfg(test)]
pub use process::forget_variables;
pub use process::{
    COMMANDS_IN_SHELL, completion_programs, completion_variables, execute, open_url,
    open_with_association, program_start, prompt_mark,
};
pub use processes::{end_process, process_alive, process_folder, processes};
pub use properties::{
    accounts, file_description, file_properties, set_append, set_file_times, set_group,
    set_immutable, set_mode, set_owner,
};
pub use screen_picture::{hide_screen_picture, screen_pixels, show_screen_picture};
pub use terminal_start::reopen_in_plain_console;
pub use text::{from_local_time, local_time};
pub use trash::{can_recycle, has_recycle_bin, move_to_trash, recycle_bin_capacity};
pub use variables::expand_variables;
pub use video_mode::toggle_console_maximized;
pub use volumes::{
    disk_size, drive_kind, free_space, on_local_disk, search_roots, system_facts, volume_facts,
    volume_of,
};
pub use watch::watch_dir;
