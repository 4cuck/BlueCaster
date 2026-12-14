//! A failed btstack_assert reaches the host's handler with BTstack's file and
//! line, then ends the process (issue #899). Runs itself as a child process,
//! as the check ends the process it fails in.

use std::os::windows::process::CommandExt;
use std::process::Command;

unsafe extern "C" {
    /// csrc/shim.c, what btstack_assert calls
    fn btstack_assert_failed(file: *const std::ffi::c_char, line_nr: u16) -> !;
}

const CHILD: &str = "BLUECASTER_CHECK_FAILED_CHILD";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[test]
fn a_failed_check_names_its_file_and_line_then_ends_the_process() {
    if std::env::var_os(CHILD).is_some() {
        btstack_sys::on_check_failed(|reason| println!("handler: {reason}"));
        // SAFETY: a literal; the call does not return
        unsafe { btstack_assert_failed(c"hci.c".as_ptr(), 683) };
    }
    let out = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "a_failed_check_names_its_file_and_line_then_ends_the_process", "--nocapture"])
        .env(CHILD, "1")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!out.status.success(), "the process went on: {stdout}");
    assert!(stdout.contains("handler: BTstack check failed: hci.c:683"), "{stdout}");
}
