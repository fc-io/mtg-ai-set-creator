//! An art backend picked in the background: [`choose_backend`] asks the
//! CLIs (`codex features list`, `codex login status`: a quarter of a
//! second), which a window opening shouldn't wait for. [`Deferred`] stands
//! in for the backend until it's picked; asked anything that needs it
//! before then (a name, an image), it waits for the pick, while
//! [`Deferred::takes_references`] answers at once, as a card tab assumes.
//!
//! [`choose_backend`]: super::choose_backend

use std::sync::{Arc, OnceLock};

use futures::future::BoxFuture;

use super::{ArtBackend, ArtRequest, Generated};

pub struct Deferred {
    chosen: Arc<OnceLock<Arc<dyn ArtBackend>>>,
    choose: fn() -> Arc<dyn ArtBackend>,
}

impl Deferred {
    /// Nothing is asked yet: call [`Self::pick`] off the main thread.
    pub fn new(choose: fn() -> Arc<dyn ArtBackend>) -> Self {
        Deferred { chosen: Arc::default(), choose }
    }

    /// The backend: picked now if it isn't yet (or waiting while another
    /// thread picks it).
    pub fn pick(&self) -> Arc<dyn ArtBackend> {
        self.chosen.get_or_init(self.choose).clone()
    }

    fn get(&self) -> &Arc<dyn ArtBackend> {
        self.chosen.get_or_init(self.choose)
    }
}

impl ArtBackend for Deferred {
    fn name(&self) -> &str {
        self.get().name()
    }

    fn generate(&self, request: ArtRequest) -> BoxFuture<'static, anyhow::Result<Generated>> {
        let (chosen, choose) = (self.chosen.clone(), self.choose);
        Box::pin(async move { chosen.get_or_init(choose).clone().generate(request).await })
    }

    /// The backend's answer once it's picked; until then yes, as a card tab
    /// assumes, and the window tells its tabs when the pick comes in.
    fn takes_references(&self) -> bool {
        self.chosen.get().is_none_or(|backend| backend.takes_references())
    }

    fn seconds_per_image(&self) -> u32 {
        self.get().seconds_per_image()
    }

    fn has_image_allowance(&self) -> bool {
        self.get().has_image_allowance()
    }

    fn max_parallel(&self) -> usize {
        self.get().max_parallel()
    }

    fn images_per_minute(&self) -> Option<f64> {
        self.get().images_per_minute()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    struct Slow;

    impl ArtBackend for Slow {
        fn name(&self) -> &str {
            "Slow"
        }

        fn generate(&self, _: ArtRequest) -> BoxFuture<'static, anyhow::Result<Generated>> {
            Box::pin(async { anyhow::bail!("slow draws nothing") })
        }

        fn seconds_per_image(&self) -> u32 {
            90
        }

        fn has_image_allowance(&self) -> bool {
            true
        }

        fn max_parallel(&self) -> usize {
            2
        }

        fn images_per_minute(&self) -> Option<f64> {
            Some(0.5)
        }
    }

    const PICK: Duration = Duration::from_millis(300);

    fn slow_pick() -> Arc<dyn ArtBackend> {
        std::thread::sleep(PICK);
        Arc::new(Slow)
    }

    /// Made and asked about references at once: what a window opening
    /// does, which used to wait for the CLIs.
    #[test]
    fn nothing_waits_for_the_pick_until_the_backend_is_needed() {
        let started = Instant::now();
        let deferred = Deferred::new(slow_pick);
        assert!(deferred.takes_references(), "a tab's assumption until picked");
        assert!(started.elapsed() < PICK / 3, "{:?}", started.elapsed());
        // Picked on another thread; asking the name waits for that pick.
        let deferred = Arc::new(deferred);
        let picking = std::thread::spawn({
            let deferred = deferred.clone();
            move || deferred.pick().name().to_string()
        });
        assert_eq!(deferred.name(), "Slow");
        assert!(started.elapsed() >= PICK);
        assert!(started.elapsed() < PICK * 2, "picked once: {:?}", started.elapsed());
        assert_eq!(picking.join().unwrap(), "Slow");
        assert!(!deferred.takes_references(), "the backend's answer once picked");
    }

    #[test]
    fn it_answers_as_the_backend_picked() {
        let deferred = Deferred::new(|| Arc::new(Slow));
        assert_eq!(deferred.seconds_per_image(), 90);
        assert!(deferred.has_image_allowance());
        assert_eq!(deferred.max_parallel(), 2);
        assert_eq!(deferred.images_per_minute(), Some(0.5));
        let request = ArtRequest {
            prompts: vec!["A bat".into()],
            aspect: 1.35,
            n: 1,
            seed: "Bat".into(),
            frame: card::Frame::Black,
            references: Vec::new(),
            images: Vec::new(),
        };
        let err = futures::executor::block_on(deferred.generate(request)).unwrap_err();
        assert_eq!(err.to_string(), "slow draws nothing");
        assert!(Arc::ptr_eq(&deferred.pick(), &deferred.pick()), "picked once");
    }
}
