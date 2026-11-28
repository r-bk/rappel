use libc::c_uint;
use pty_process::blocking::Command;

pub fn inherit_stdio_only(command: Command) -> Command {
    // SAFETY: the closure runs in the child between fork and exec, where the
    // copy of a process with threads may make async-signal-safe calls only.
    // It makes one system call, close_range, with the three unsigned ints it
    // takes, and touches no memory of the process. With CLOSE_RANGE_CLOEXEC
    // the call marks the descriptors of the child from 3 up close-on-exec and
    // closes none (close_range(2)), so the pipe through which std reports a
    // failed exec stays open. The parent keeps its own table as it was. When
    // the call fails, as before Linux 5.11, the descriptors stay as they are.
    unsafe {
        command.pre_exec(|| {
            let first: c_uint = 3;
            libc::syscall(
                libc::SYS_close_range,
                first,
                c_uint::MAX,
                libc::CLOSE_RANGE_CLOEXEC,
            );
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{fs::File, os::unix::fs::MetadataExt};

    use pty_process::blocking::{Command, open};
    use rustix::pipe::{PipeFlags, pipe_with};

    use super::inherit_stdio_only;

    // Runs a shell on a new PTY, through the given step, that succeeds when
    // it holds no end of the pipe with the given inode.
    fn holds_no_end(step: fn(Command) -> Command, inode: u64) -> bool {
        let (_pty, pts) = open().unwrap();
        let script = format!(r"! ls -l /proc/$$/fd | grep -q 'pipe:\[{inode}\]'");
        let command = step(Command::new("/bin/sh").arg("-c").arg(script));
        command.spawn(pts).unwrap().wait().unwrap().success()
    }

    // Exercises the descriptors that a child inherits. Simulates a
    // descriptor that rappel holds without close-on-exec when it starts the
    // shell.
    #[test]
    fn the_child_inherits_no_descriptor_from_3_up() {
        // Open a pipe whose ends lack close-on-exec, and read its inode.
        let (read, write) = pipe_with(PipeFlags::empty()).unwrap();
        let read = File::from(read);
        let inode = read.metadata().unwrap().ino();
        // Without the step the child holds the pipe, which shows that the
        // script sees it.
        assert!(!holds_no_end(|command| command, inode));
        // With the step it holds no end.
        assert!(holds_no_end(inherit_stdio_only, inode));
        // Close the pipe only now, so that it stays open for both children.
        drop((read, write));
    }

    // Exercises a program that cannot run. Simulates a shell that does not
    // exist, whose failed exec the child reports through a pipe of std.
    #[test]
    fn a_missing_program_still_fails_to_spawn() {
        // Spawn a program that does not exist.
        let (_pty, pts) = open().unwrap();
        let command = Command::new("/nonexistent/rappel/program");
        assert!(inherit_stdio_only(command).spawn(pts).is_err());
    }
}
