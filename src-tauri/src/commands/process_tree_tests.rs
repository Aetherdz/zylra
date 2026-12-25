use super::*;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Instant;

fn alive(pid: i32) -> bool {
    if unsafe { libc::kill(pid, 0) } != 0 {
        return false;
    }
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => {
            let state = stat
                .rsplit_once(')')
                .and_then(|(_, rest)| rest.trim_start().chars().next());
            state != Some('Z')
        }
        Err(_) => false,
    }
}

#[test]
fn kill_child_terminates_grandchildren() {
    let dir = std::env::temp_dir().join(format!("zylra-kill-tree-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pid_file = dir.join("grandchild.pid");
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg(format!(
            "sleep 30 & echo $! > '{}'; wait",
            pid_file.display()
        ))
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command.process_group(0);
    let mut child = command.spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let grandchild = loop {
        if let Ok(text) = std::fs::read_to_string(&pid_file) {
            if let Ok(pid) = text.trim().parse::<i32>() {
                break pid;
            }
        }
        assert!(Instant::now() < deadline, "grandchild pid not written");
        thread::sleep(Duration::from_millis(20));
    };
    assert!(alive(grandchild));
    terminate_process_tree(&mut child);
    let deadline = Instant::now() + Duration::from_secs(2);
    while alive(grandchild) {
        assert!(Instant::now() < deadline, "grandchild survived");
        thread::sleep(Duration::from_millis(20));
    }
    assert!(!alive(child.id() as i32));
    let _ = std::fs::remove_dir_all(&dir);
}
