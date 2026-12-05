use std::sync::Arc;

use gpui::{Context, Window};
use uuid::Uuid;

use super::flow::{ConnectionPurpose, Outcome, cloud_connected};
use super::{Page, Setup};
use crate::cloud::{ApiError, CloudClient, Computer, ComputerState, DeviceCode, Session, Team};
use crate::engine::{CloudAction, CloudProbe, VerifiedVoice, Voice};

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(super) enum CloudStep {
    #[default]
    RequestingCode,
    Approval,
    Expired,
    SignInFailed,
    Loading,
    Computers,
    Checking,
    Missing,
    Installing,
    InstallFailed,
    Unavailable,
    CheckFailed,
    Ready,
}

#[derive(Default)]
pub(super) struct CloudFlow {
    pub(super) step: CloudStep,
    session: Option<Arc<Session>>,
    pub(super) code: Option<Arc<DeviceCode>>,
    pub(super) teams: Vec<Team>,
    pub(super) team: Option<Uuid>,
    pub(super) computers: Vec<Computer>,
    pub(super) computer: Option<Computer>,
    ready: Option<Box<VerifiedVoice>>,
}

pub(super) enum CloudEvent {
    Code(Arc<DeviceCode>),
    Session(Arc<Session>),
    Teams(Vec<Team>),
    Computers(Vec<Computer>),
    Probe(CloudProbe),
}

impl Setup {
    pub(super) fn cloud_model_needs_download(&self) -> bool {
        self.cloud
            .ready
            .as_ref()
            .is_some_and(|ready| !ready.doctor.stt.installed)
    }

    pub(super) fn open_cloud(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.job.is_some() || self.capture.is_some() {
            return;
        }
        self.cloud = CloudFlow::default();
        self.open(Page::Cloud, window, cx);
        let file = self.paths.cloud_session();
        self.run("Opening iii Cloud", window, cx, move |_| async move {
            let cached = Session::load(&file).await?;
            let event = match cached {
                Some(session) => CloudEvent::Session(Arc::new(session)),
                None => CloudEvent::Code(Arc::new(CloudClient::new()?.start_sign_in().await?)),
            };
            Ok(Outcome::Cloud(event))
        });
    }

    pub(super) fn request_cloud_code(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.job.is_some() {
            return;
        }
        self.cloud.step = CloudStep::RequestingCode;
        self.cloud.code = None;
        self.run("Requesting a sign-in code", window, cx, |_| async {
            let code = CloudClient::new()?.start_sign_in().await?;
            Ok(Outcome::Cloud(CloudEvent::Code(Arc::new(code))))
        });
    }

    fn await_cloud_approval(
        &mut self,
        code: Arc<DeviceCode>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.cloud.step = CloudStep::Approval;
        self.cloud.code = Some(Arc::clone(&code));
        let file = self.paths.cloud_session();
        self.run(
            "Waiting for browser approval",
            window,
            cx,
            move |_| async move {
                let session = CloudClient::new()?
                    .await_approval(&code)
                    .await?
                    .save(file)
                    .await?;
                Ok(Outcome::Cloud(CloudEvent::Session(Arc::new(session))))
            },
        );
    }

    fn load_cloud_teams(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(session) = self.cloud.session.clone() else {
            self.request_cloud_code(window, cx);
            return;
        };
        self.cloud.step = CloudStep::Loading;
        self.run("Loading teams", window, cx, move |_| async move {
            let teams = CloudClient::new()?.teams(&session).await?;
            Ok(Outcome::Cloud(CloudEvent::Teams(teams)))
        });
    }

    pub(super) fn choose_cloud_team(
        &mut self,
        team: Uuid,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.job.is_some() {
            return;
        }
        let Some(session) = self.cloud.session.clone() else {
            self.request_cloud_code(window, cx);
            return;
        };
        self.cloud.step = CloudStep::Loading;
        self.cloud.team = Some(team);
        self.cloud.computers.clear();
        self.cloud.computer = None;
        self.cloud.ready = None;
        self.run("Loading Cloud Computers", window, cx, move |_| async move {
            let computers = CloudClient::new()?.computers(&session, team).await?;
            Ok(Outcome::Cloud(CloudEvent::Computers(computers)))
        });
    }

    pub(super) fn refresh_cloud_computers(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let Some(team) = self.cloud.team {
            self.choose_cloud_team(team, window, cx);
        } else if self.job.is_none() {
            self.load_cloud_teams(window, cx);
        }
    }

    pub(super) fn select_cloud_computer(
        &mut self,
        computer: Computer,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.job.is_some() || computer.state != ComputerState::Running {
            return;
        }
        self.cloud.computer = Some(computer);
        self.check_cloud_voice(CloudAction::Check, window, cx);
    }

    pub(super) fn check_cloud_voice(
        &mut self,
        action: CloudAction,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.job.is_some()
            || action == CloudAction::Install
                && !matches!(
                    self.cloud.step,
                    CloudStep::Missing | CloudStep::InstallFailed
                )
        {
            return;
        }
        let Some(computer) = self.cloud.computer.clone() else {
            return;
        };
        let Some(session) = self.cloud.session.clone() else {
            self.request_cloud_code(window, cx);
            return;
        };
        self.cloud.ready = None;
        let (step, label) = match action {
            CloudAction::Check => (CloudStep::Checking, "Checking Voice Worker"),
            CloudAction::Install => (CloudStep::Installing, "Installing Voice Worker"),
        };
        self.cloud.step = step;
        self.run(label, window, cx, move |_| async move {
            let result =
                Voice::cloud(computer.name, computer.endpoint.as_str(), &session, action).await?;
            Ok(Outcome::Cloud(CloudEvent::Probe(result)))
        });
    }

    pub(super) fn accept_cloud_engine(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.job.is_some() {
            return;
        }
        let Some(ready) = self.cloud.ready.take() else {
            return;
        };
        let purpose = if self.preferences.is_some() {
            ConnectionPurpose::Change
        } else {
            ConnectionPurpose::CloudOnboard
        };
        self.run(
            "Preparing the connection",
            window,
            cx,
            move |_| async move { Ok(cloud_connected(*ready, purpose).await) },
        );
    }

    pub(super) fn cloud_completed(
        &mut self,
        event: CloudEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            CloudEvent::Code(code) => self.await_cloud_approval(code, window, cx),
            CloudEvent::Session(session) => {
                self.cloud.session = Some(session);
                self.cloud.code = None;
                self.load_cloud_teams(window, cx);
            }
            CloudEvent::Teams(teams) => {
                self.cloud.teams = teams;
                let team = self
                    .cloud
                    .teams
                    .iter()
                    .find(|team| Some(team.id) == self.cloud.team)
                    .or_else(|| self.cloud.teams.first())
                    .map(|team| team.id);
                if let Some(team) = team {
                    self.choose_cloud_team(team, window, cx);
                } else {
                    self.cloud.team = None;
                    self.cloud.computers.clear();
                    self.cloud.step = CloudStep::Computers;
                }
            }
            CloudEvent::Computers(computers) => {
                self.cloud.computers = computers;
                self.cloud.step = CloudStep::Computers;
            }
            CloudEvent::Probe(CloudProbe::Ready(ready)) => {
                self.cloud.ready = Some(ready);
                self.cloud.step = CloudStep::Ready;
            }
            CloudEvent::Probe(CloudProbe::Missing) => self.cloud.step = CloudStep::Missing,
            CloudEvent::Probe(CloudProbe::Unavailable) => self.cloud.step = CloudStep::Unavailable,
        }
    }

    pub(super) fn cloud_failed(
        &mut self,
        error: anyhow::Error,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let api = error.downcast_ref::<ApiError>();
        if matches!(api, Some(ApiError::SignInRequired)) && self.cloud.session.take().is_some() {
            self.request_cloud_code(window, cx);
            return;
        }
        self.cloud.step = match self.cloud.step {
            CloudStep::Approval if matches!(api, Some(ApiError::Expired)) => CloudStep::Expired,
            CloudStep::Approval | CloudStep::RequestingCode => CloudStep::SignInFailed,
            CloudStep::Loading => CloudStep::Computers,
            CloudStep::Installing => CloudStep::InstallFailed,
            _ => CloudStep::CheckFailed,
        };
        self.error = Some(if let Some(api) = api {
            api.to_string()
        } else {
            // Use the local operation context and not arbitrary remote error chains.
            error.to_string()
        });
    }

    pub(super) fn cloud_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.job = None;
        self.progress = None;
        self.error = None;
        match self.cloud.step {
            CloudStep::Checking
            | CloudStep::Missing
            | CloudStep::Installing
            | CloudStep::InstallFailed
            | CloudStep::Unavailable
            | CloudStep::CheckFailed
            | CloudStep::Ready => {
                self.cloud.computer = None;
                self.cloud.ready = None;
                self.cloud.step = CloudStep::Computers;
                cx.notify();
            }
            _ => {
                self.cloud = CloudFlow::default();
                self.open(Page::Engine, window, cx);
            }
        }
    }

    pub(super) fn cloud_dashboard(&self) -> String {
        self.cloud
            .teams
            .iter()
            .find(|team| Some(team.id) == self.cloud.team)
            .map_or_else(
                || crate::cloud::DASHBOARD.to_owned(),
                Team::create_computer_url,
            )
    }

    pub(super) fn copy_device_code(&self, cx: &mut Context<Self>) {
        if let Some(code) = &self.cloud.code {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.code.clone()));
        }
    }
}
