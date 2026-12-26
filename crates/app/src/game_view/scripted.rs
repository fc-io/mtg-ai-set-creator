//! A transport that never calls a provider, for tests and screenshot
//! runs: replies come from a script (or a function of the request), and
//! every request is noted so a test can count what would have been sent.
use crate::game_llm::Transport;
use anyhow::{Result, anyhow};
use card::game::bot::{Request, Role};
use futures::channel::oneshot;
use futures::future::BoxFuture;
use std::cell::RefCell;
use std::collections::VecDeque;

/// One scripted answer.
pub(crate) enum Reply {
    Text(String),
    Fail(String),
    /// Wait until the test sends the reply (or drops the sender).
    Held(oneshot::Receiver<Result<String>>),
}

/// An answer for a request the script doesn't cover.
type Answer = Box<dyn Fn(&Request) -> Result<String>>;

pub(crate) struct Scripted {
    model: Option<String>,
    replies: RefCell<VecDeque<Reply>>,
    /// Answers for whatever the script doesn't cover.
    answer: Option<Answer>,
    /// Every request asked for, in order.
    pub asked: RefCell<Vec<Request>>,
    /// The model each went to.
    pub models: RefCell<Vec<String>>,
}

impl Scripted {
    pub(crate) fn new(model: &str) -> Self {
        Self {
            model: Some(model.to_owned()),
            replies: Default::default(),
            answer: None,
            asked: Default::default(),
            models: Default::default(),
        }
    }

    /// No AI connected.
    pub(crate) fn none() -> Self {
        Self { model: None, ..Self::new("") }
    }

    /// Answer every request with `f`.
    pub(crate) fn answering(model: &str, f: impl Fn(&Request) -> Result<String> + 'static) -> Self {
        Self { answer: Some(Box::new(f)), ..Self::new(model) }
    }

    pub(crate) fn reply(&self, text: &str) {
        self.replies.borrow_mut().push_back(Reply::Text(text.to_owned()));
    }

    pub(crate) fn fail(&self, why: &str) {
        self.replies.borrow_mut().push_back(Reply::Fail(why.to_owned()));
    }

    /// A reply that waits: send it (or drop the sender) to let it go.
    pub(crate) fn hold(&self) -> oneshot::Sender<Result<String>> {
        let (send, receive) = oneshot::channel();
        self.replies.borrow_mut().push_back(Reply::Held(receive));
        send
    }

    /// The roles asked so far.
    pub(crate) fn roles(&self) -> Vec<Role> {
        self.asked.borrow().iter().map(|r| r.role).collect()
    }
}

impl Transport for Scripted {
    fn model(&self) -> Option<String> {
        self.model.clone()
    }

    fn ask(&self, model: &str, request: Request) -> BoxFuture<'static, Result<String>> {
        self.models.borrow_mut().push(model.to_owned());
        let next = self.replies.borrow_mut().pop_front();
        let reply = match next {
            Some(reply) => reply,
            None => match &self.answer {
                Some(f) => match f(&request) {
                    Ok(text) => Reply::Text(text),
                    Err(e) => Reply::Fail(format!("{e:#}")),
                },
                None => Reply::Fail(format!("No reply scripted for the {}.", request.role.label())),
            },
        };
        self.asked.borrow_mut().push(request);
        match reply {
            Reply::Text(text) => Box::pin(async move { Ok(text) }),
            Reply::Fail(why) => Box::pin(async move { Err(anyhow!(why)) }),
            Reply::Held(receive) => {
                Box::pin(async move { receive.await.unwrap_or_else(|_| Err(anyhow!("The reply was dropped."))) })
            }
        }
    }
}
