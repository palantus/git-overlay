use std::{
    path::PathBuf,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use iced::{futures::StreamExt, Subscription};
use notify::{RecursiveMode, Watcher};

const REFRESH_INTERVAL: Duration = Duration::from_secs(60);
const DEBOUNCE_INTERVAL: Duration = Duration::from_millis(300);

pub fn subscription(paths: Vec<PathBuf>) -> Subscription<()> {
    let stream = iced::futures::stream::unfold(
        (
            paths,
            None::<iced::futures::channel::mpsc::UnboundedReceiver<()>>,
        ),
        |(paths, receiver)| async move {
            let mut receiver = match receiver {
                Some(receiver) => receiver,
                None => {
                    let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
                    thread::spawn(move || monitor(paths, sender));
                    receiver
                }
            };

            let event = receiver.next().await?;
            Some((event, (Vec::new(), Some(receiver))))
        },
    );

    iced::subscription::run_with_id("repository-status-monitor", stream)
}

fn monitor(paths: Vec<PathBuf>, sender: iced::futures::channel::mpsc::UnboundedSender<()>) {
    let (event_sender, event_receiver) = mpsc::channel();
    let callback = move |_event: notify::Result<notify::Event>| {
        let _ = event_sender.send(());
    };

    let Ok(mut watcher) = notify::recommended_watcher(callback) else {
        periodic_fallback(sender);
        return;
    };

    for path in paths {
        if path.is_dir() {
            let _ = watcher.watch(&path, RecursiveMode::Recursive);
        }
    }

    let mut last_refresh = Instant::now();
    let mut pending_refresh = None;

    loop {
        let deadline = next_refresh_deadline(last_refresh, pending_refresh);
        let timeout = deadline.saturating_duration_since(Instant::now());

        match event_receiver.recv_timeout(timeout) {
            Ok(()) => pending_refresh = Some(Instant::now() + DEBOUNCE_INTERVAL),
            Err(RecvTimeoutError::Timeout) => {
                if sender.unbounded_send(()).is_err() {
                    return;
                }
                last_refresh = Instant::now();
                pending_refresh = None;
            }
            Err(RecvTimeoutError::Disconnected) => {
                periodic_fallback(sender);
                return;
            }
        }
    }
}

fn periodic_fallback(sender: iced::futures::channel::mpsc::UnboundedSender<()>) {
    loop {
        thread::sleep(REFRESH_INTERVAL);
        if sender.unbounded_send(()).is_err() {
            return;
        }
    }
}

fn next_refresh_deadline(last_refresh: Instant, pending_refresh: Option<Instant>) -> Instant {
    let fallback = last_refresh + REFRESH_INTERVAL;
    pending_refresh.map_or(fallback, |deadline| deadline.min(fallback))
}

#[cfg(test)]
mod tests {
    use super::next_refresh_deadline;
    use std::time::{Duration, Instant};

    #[test]
    fn filesystem_events_are_debounced_before_periodic_fallback() {
        let last_refresh = Instant::now();
        let debounce = last_refresh + Duration::from_millis(300);
        let fallback = last_refresh + Duration::from_secs(60);

        assert_eq!(
            next_refresh_deadline(last_refresh, Some(debounce)),
            debounce
        );
        assert_eq!(next_refresh_deadline(last_refresh, None), fallback);
    }

    #[test]
    fn periodic_fallback_caps_a_long_debounce() {
        let last_refresh = Instant::now();
        let fallback = last_refresh + Duration::from_secs(60);
        let long_debounce = last_refresh + Duration::from_secs(120);

        assert_eq!(
            next_refresh_deadline(last_refresh, Some(long_debounce)),
            fallback
        );
    }
}
