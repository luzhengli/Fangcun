//! 跨进程写锁（C-07、K-23）：`~/.fangcun/lock` 上的文件排他锁。
//!
//! 命令行和桌面应用是不同的进程，内核里的 `Mutex` 管不到对方。应用计划、读改写方寸自己的
//! 登记表这类操作都先拿这把锁。进程退出（包括崩溃）时操作系统自动释放。
//!
//! 同一线程里可以重复拿（例如持锁时又走到自动登记）：内层拿到的是空守卫。

use std::cell::RefCell;
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::marker::PhantomData;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::paths::FangcunHome;
use crate::{Error, Result};

/// 等别的进程放锁的上限。
pub(crate) const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
const RETRY_EVERY: Duration = Duration::from_millis(20);

thread_local! {
    static HELD: RefCell<HashSet<PathBuf>> = RefCell::new(HashSet::new());
}

/// 拿着锁的凭据，丢掉时释放。不能跨线程传递（重入记录是按线程记的）。
#[must_use = "丢掉守卫就等于没加锁"]
pub(crate) struct WriteLock {
    /// 最外层的守卫记着路径和打开的锁文件；重入的内层两个都没有。
    outer: Option<(PathBuf, File)>,
    _not_send: PhantomData<*const ()>,
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        if let Some((path, _file)) = &self.outer {
            HELD.with(|held| held.borrow_mut().remove(path));
        }
    }
}

/// 拿写锁。超过 `timeout` 还拿不到返回 [`Error::Busy`]，这时什么都没写。
pub(crate) fn acquire(home: &FangcunHome, timeout: Duration) -> Result<WriteLock> {
    let path = home.lock_file();
    let guard = |outer| WriteLock {
        outer,
        _not_send: PhantomData,
    };
    if HELD.with(|held| held.borrow().contains(&path)) {
        return Ok(guard(None));
    }
    let io = |source| Error::Io {
        path: path.clone(),
        source,
    };
    fs::create_dir_all(home.root()).map_err(io)?;
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(io)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => break,
            Err(TryLockError::WouldBlock) => {
                if start.elapsed() >= timeout {
                    return Err(Error::Busy(timeout.as_secs().max(1)));
                }
                std::thread::sleep(RETRY_EVERY);
            }
            Err(TryLockError::Error(source)) => return Err(io(source)),
        }
    }
    HELD.with(|held| held.borrow_mut().insert(path.clone()));
    Ok(guard(Some((path.clone(), file))))
}
