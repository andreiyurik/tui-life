use crate::error::{Error, Refusal, Result};
use crate::post::{FORGOTTEN, GLANCE, Post, is_forgotten_by_the_other, refusal, refuse};
use crate::state::Device;
use crate::wire::{Message, hear, say};
use iroh::EndpointId;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use life_tools::errands::Carried;
use life_tools::errands::pocket::Pocket;
use std::time::Duration;
use tokio::time::{Instant, sleep, timeout};

const LONGEST_WAIT_FOR_NEWS: Duration = Duration::from_secs(20);
const PATIENCE_WHEN_LEAVING: Duration = Duration::from_secs(5);

impl Post {
    pub async fn talk(&self, device: &Device, pocket: &Pocket, waits: bool) -> Result<()> {
        self.still_knows(device.id, &device.name)?;
        let mut line = self.line.lock().await;
        let held = line.take().filter(|held| held.remote_id() == device.id && held.close_reason().is_none());
        let connection = match held {
            Some(held) => held,
            None => self.connect(&device.name, device.id, &device.at).await?,
        };
        let talked = tokio::select! {
            talked = self.exchange(&connection, device, pocket, waits) => talked,
            () = self.forgotten(device.id) => Err(Error::Forgotten(device.name.clone())),
        };
        match talked {
            Ok(()) => *line = Some(connection),
            Err(Error::Forgotten(_)) => connection.close(FORGOTTEN, b""),
            Err(_) if is_forgotten_by_the_other(&connection) => {
                return Err(Error::Refused { by: device.name.clone(), why: Refusal::Stranger });
            }
            Err(_) => {}
        }
        talked
    }

    async fn exchange(
        &self,
        connection: &Connection,
        device: &Device,
        pocket: &Pocket,
        waits: bool,
    ) -> Result<()> {
        let (mut send, mut recv) = connection.open_bi().await.map_err(Error::broken)?;
        let laptop = device.id.to_string();
        let changes = pocket.changes();
        let carried = pocket.carry(&laptop, (self.home.clock)(), waits)?;
        say(&mut send, &Message::Talk { carried }).await?;
        let has_more_to_say = async {
            while waits && pocket.changes() == changes {
                sleep(GLANCE).await;
            }
        };
        let hearing = hear(&mut recv);
        tokio::pin!(hearing);
        let heard = tokio::select! {
            heard = &mut hearing => heard,
            () = has_more_to_say => {
                let _ = send.finish();
                timeout(PATIENCE_WHEN_LEAVING, hearing).await.map_err(Error::broken)?
            }
        };
        match heard? {
            Message::Told { told } => Ok(pocket.hear(&laptop, told)?),
            message => Err(refusal(message, &device.name)),
        }
    }

    pub(crate) async fn answer_talk(
        &self,
        send: &mut SendStream,
        recv: &mut RecvStream,
        id: EndpointId,
        carried: Carried,
    ) -> Result<()> {
        let Some(shelf) = &self.home.shelf else { return refuse(send, Refusal::Unknown).await };
        let (from, carried) = (id.to_string(), carried.within_bounds());
        let Ok(refusals) = shelf.take(&from, &carried) else {
            return refuse(send, Refusal::CannotSave).await;
        };
        let began = Instant::now();
        loop {
            let version = shelf.version();
            let told = shelf.told(&from, &carried, &refusals)?;
            let is_news = !told.answers.is_empty()
                || !told.unknown.is_empty()
                || carried.standing.as_ref() != Some(&told.standing);
            if is_news || !carried.waits || began.elapsed() >= LONGEST_WAIT_FOR_NEWS {
                return say(send, &Message::Told { told }).await;
            }
            let mut nothing = [0; 1];
            let something_changes = async {
                while shelf.version() == version
                    && shelf.standing() == told.standing
                    && began.elapsed() < LONGEST_WAIT_FOR_NEWS
                {
                    sleep(GLANCE).await;
                }
            };
            tokio::select! {
                () = something_changes => {}
                _ = recv.read(&mut nothing) => return say(send, &Message::Told { told }).await,
            }
        }
    }

    pub(crate) fn keep_requests_tidy(&self) -> Result<()> {
        let Some(shelf) = &self.home.shelf else { return Ok(()) };
        let is_known = |from: &str| {
            from.parse::<EndpointId>().is_ok_and(|id| self.home.state.is_known(id).unwrap_or(true))
        };
        shelf.keep_only(is_known)?;
        shelf.tidy()?;
        Ok(())
    }
}
