use std::ffi::{OsStr, OsString};
use std::sync::{Mutex, MutexGuard, OnceLock};

fn environment_mutex() -> &'static Mutex<()> {
    static ENVIRONMENT_MUTEX: OnceLock<Mutex<()>> = OnceLock::new();
    ENVIRONMENT_MUTEX.get_or_init(|| Mutex::new(()))
}

#[allow(dead_code)]
pub(crate) struct EnvGuard {
    _lock: MutexGuard<'static, ()>,
    original_values: Vec<(OsString, Option<OsString>)>,
}

#[allow(dead_code)]
impl EnvGuard {
    pub(crate) fn set<I, K, V>(variables: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        let lock = environment_mutex()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut guard = Self {
            _lock: lock,
            original_values: Vec::new(),
        };

        guard.set_values(variables);
        guard
    }

    fn set_values<I, K, V>(&mut self, variables: I)
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        for (key, value) in variables {
            let key = OsString::from(key.as_ref());
            self.original_values
                .push((key.clone(), std::env::var_os(&key)));
            unsafe {
                std::env::set_var(&key, value);
            }
        }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        for (key, original) in self.original_values.drain(..).rev() {
            unsafe {
                if let Some(value) = original {
                    std::env::set_var(key, value);
                } else {
                    std::env::remove_var(key);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::EnvGuard;
    use std::sync::{Arc, Barrier, mpsc};
    use std::thread;
    use std::time::Duration;

    #[test]
    fn restores_existing_value() {
        let key = format!("SINOTA_ENV_TEST_SUPPORT_EXISTING_{}", std::process::id());
        assert!(std::env::var_os(&key).is_none());

        {
            let mut guard = EnvGuard::set([(key.as_str(), "original")]);
            guard.set_values([(key.as_str(), "sinota-env-test-value")]);
            assert_eq!(
                std::env::var_os(&key).as_deref(),
                Some("sinota-env-test-value".as_ref())
            );
        }

        assert!(std::env::var_os(key).is_none());
    }

    #[test]
    fn restores_synthetic_existing_value_after_panic() {
        let key = format!(
            "SINOTA_ENV_TEST_SUPPORT_EXISTING_PANIC_{}",
            std::process::id()
        );
        assert!(std::env::var_os(&key).is_none());

        let result = std::panic::catch_unwind(|| {
            let mut guard = EnvGuard::set([(key.as_str(), "original")]);
            guard.set_values([(key.as_str(), "sinota-env-test-value")]);
            panic!("intentional test panic after synthetic existing-value setup");
        });

        assert!(result.is_err());
        assert!(std::env::var_os(key).is_none());
    }

    #[test]
    fn removes_previously_absent_value() {
        let key = format!("SINOTA_ENV_TEST_SUPPORT_ABSENT_{}", std::process::id());
        assert!(std::env::var_os(&key).is_none());

        {
            let _guard = EnvGuard::set([(key.as_str(), "temporary")]);
            assert_eq!(
                std::env::var_os(&key).as_deref(),
                Some("temporary".as_ref())
            );
        }

        assert!(std::env::var_os(key).is_none());
    }

    #[test]
    fn restores_values_after_panic() {
        let key = format!("SINOTA_ENV_TEST_SUPPORT_PANIC_{}", std::process::id());
        assert!(std::env::var_os(&key).is_none());

        let result = std::panic::catch_unwind(|| {
            let _guard = EnvGuard::set([(key.as_str(), "temporary")]);
            panic!("intentional test panic");
        });

        assert!(result.is_err());
        assert!(std::env::var_os(key).is_none());
    }

    #[test]
    fn recovers_after_lock_is_poisoned() {
        let poisoned_key = format!("SINOTA_ENV_TEST_SUPPORT_POISONED_{}", std::process::id());
        let result = std::panic::catch_unwind(|| {
            let _guard = EnvGuard::set([(poisoned_key.as_str(), "temporary")]);
            panic!("intentional test panic");
        });
        assert!(result.is_err());

        let key = format!("SINOTA_ENV_TEST_SUPPORT_RECOVERY_{}", std::process::id());
        {
            let _guard = EnvGuard::set([(key.as_str(), "temporary")]);
            assert_eq!(
                std::env::var_os(&key).as_deref(),
                Some("temporary".as_ref())
            );
        }

        assert!(std::env::var_os(key).is_none());
    }

    #[test]
    fn serializes_concurrent_guards() {
        let key = format!("SINOTA_ENV_TEST_SUPPORT_CONCURRENT_{}", std::process::id());
        assert!(std::env::var_os(&key).is_none());

        let (first_ready_sender, first_ready_receiver) = mpsc::channel();
        let (release_sender, release_receiver) = mpsc::channel();
        let (second_entered_sender, second_entered_receiver) = mpsc::channel();
        let start_second = Arc::new(Barrier::new(2));

        let first_key = key.clone();
        let first = thread::spawn(move || {
            let _guard = EnvGuard::set([(first_key.as_str(), "first")]);
            first_ready_sender.send(()).unwrap();
            release_receiver.recv().unwrap();
            assert_eq!(
                std::env::var_os(&first_key).as_deref(),
                Some("first".as_ref())
            );
        });
        first_ready_receiver.recv().unwrap();

        let second_key = key.clone();
        let start_second_for_thread = Arc::clone(&start_second);
        let second = thread::spawn(move || {
            start_second_for_thread.wait();
            let _guard = EnvGuard::set([(second_key.as_str(), "second")]);
            second_entered_sender.send(()).unwrap();
            assert_eq!(
                std::env::var_os(&second_key).as_deref(),
                Some("second".as_ref())
            );
        });
        start_second.wait();

        assert!(
            second_entered_receiver
                .recv_timeout(Duration::from_millis(100))
                .is_err()
        );
        release_sender.send(()).unwrap();
        first.join().unwrap();
        second.join().unwrap();

        assert!(std::env::var_os(key).is_none());
    }
}
