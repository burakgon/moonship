//! Both the inline workspace and file/review prompts start conversations
//! through the same checked request, including the idempotent receipt key.
use super::*;
use crate::app::pane::{Ask, Asker};
use crate::settings::Settings;

pub(crate) enum Submission {
    Waiting,
    Sent(u32),
    Failed,
}

impl FirstMessage {
    pub(crate) fn submit(
        &mut self,
        parent: u32,
        folder: Option<&str>,
        text: &str,
        connection: &Connection,
        settings: &Settings,
        requests: &mpsc::Sender<Ask>,
    ) {
        if !self.ready() || text.trim().is_empty() {
            return;
        }
        self.error.clear();
        let (_, mut cwd, env) = connection.shell(settings);
        // The host chooses the actual folder before starting a Helper.
        if let Some(folder) = folder {
            cwd = folder.to_owned();
        } else if connection.remote() {
            cwd = "/".into();
        }
        let question = crate::consult::Question {
            parent,
            agent: self.provider.agent.clone(),
            model: self.selection(),
            task: self.task,
            text: text.trim().into(),
            cwd,
            key: String::new(),
        };
        let question = match self.prepare(question) {
            Ok(q) => q,
            Err(reason) => {
                self.error = reason;
                return;
            }
        };
        {
            let request = if folder.is_some() {
                Request::Consult(crate::consult::Call::StartIn {
                    question,
                    env,
                    tab: self.separate,
                })
            } else if self.separate {
                Request::Consult(crate::consult::Call::StartTab { question, env })
            } else {
                // Old bridge hosts understand the original attached card.
                let call = crate::consult::Call::Start { question, env };
                if connection.remote() {
                    Request::LegacyConsult(call)
                } else {
                    Request::Consult(call)
                }
            };
            let (send, receive) = mpsc::channel();
            if requests.send((request, Some(Asker::Reply(send)))).is_ok() {
                self.waiting = Some(receive);
            } else {
                self.error = "Lost the Moonship connection".into();
            }
        }
    }

    pub(crate) fn check_submission(&mut self, connection: &Connection) -> Submission {
        let Some(waiting) = &self.waiting else {
            return Submission::Waiting;
        };
        let result = waiting.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            return Submission::Waiting;
        }
        self.waiting = None;
        match result {
            Ok((_, Reply::Opened { id })) => {
                // A failed discovery must not forget a previous selection.
                if self.model().is_some() {
                    connection.remember_model(&self.provider.agent, self.selection());
                }
                return Submission::Sent(id);
            }
            Ok((_, Reply::Failed { reason })) if reason == "malformed request" => {
                self.error = "Update Moonship on this computer to start this task.".into();
            }
            Ok((_, Reply::Failed { reason })) => self.error = reason,
            _ => self.error = "Lost the Moonship connection".into(),
        }
        Submission::Failed
    }

    pub(crate) fn status(&self) -> Option<&str> {
        self.login
            .as_deref()
            .or_else(|| (!self.error.is_empty()).then_some(self.error.as_str()))
    }
    pub(crate) fn needs_login(&self) -> bool {
        self.login.is_some()
    }
    pub(crate) fn loading(&self) -> bool {
        self.loading.is_some()
    }
    pub(crate) fn model(&self) -> Option<&Model> {
        self.models.get(self.chosen)
    }
    pub(crate) fn level_label(&self) -> Option<String> {
        self.model().filter(|m| !m.efforts.is_empty()).map(|_| {
            if self.effort.is_empty() {
                "Default".into()
            } else {
                effort_label(&self.effort)
            }
        })
    }
    pub(crate) fn options(&self) -> Option<Options> {
        let p = self.picker.as_ref()?;
        let choices = self.choices();
        let rows = self
            .matches()
            .into_iter()
            .map(|id| (id, choices[id].1.clone()))
            .collect();
        Some(Options {
            efforts: p.levels,
            query: p.filter.clone(),
            at: p.at,
            rows,
        })
    }
}
pub(crate) struct Options {
    pub efforts: bool,
    pub query: String,
    pub at: usize,
    pub rows: Vec<(usize, String)>,
}
