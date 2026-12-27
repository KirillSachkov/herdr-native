//! One authenticated phone per local engine connection. A client sees only
//! the projection in map.rs. Its JSON never becomes an arbitrary Request.
use super::{
    map,
    pictures::{Gallery, Part},
    upload::Upload,
    *,
};
use std::collections::BTreeMap;
use talk::{
    Head, Item, Message,
    wire::{AgentRow, PhoneAction, Row},
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    sync::{mpsc, watch},
};

pub(super) struct Output {
    pub tag: Uuid,
    pub data: Option<String>,
}
pub(super) struct Chat {
    send: mpsc::Sender<String>,
    language: watch::Sender<Option<bool>>,
    task: tokio::task::JoinHandle<()>,
}
impl Drop for Chat {
    fn drop(&mut self) {
        self.task.abort();
    }
}
impl Chat {
    pub fn start(
        home: Home,
        name: String,
        tag: Uuid,
        output: mpsc::Sender<Output>,
        russian: Option<bool>,
    ) -> Self {
        let (language, locale) = watch::channel(russian);
        let (send, rx) = mpsc::channel(4);
        let task = tokio::spawn(async move {
            let _ = run(&home, name, tag, &output, rx, locale).await;
            let _ = output.send(Output { tag, data: None }).await;
        });
        Self {
            send,
            task,
            language,
        }
    }

    pub fn language(&self, russian: bool) {
        self.language
            .send_if_modified(|old| old.replace(russian) != Some(russian));
    }
    pub fn post(&self, text: String) -> Result<()> {
        ensure!(text.len() <= 8 * 1024 * 1024, "message too large");
        self.send
            .try_send(text)
            .map_err(|_| anyhow::anyhow!("busy"))
    }
}
#[derive(Default)]
struct View {
    rows: BTreeMap<String, Row>,
    agents: BTreeMap<String, AgentRow>,
    plans: Vec<(String, talk::Plan)>,
    pending: BTreeMap<u64, Value>,
    ready: bool,
    chat: String,
    limit: usize,
    items: BTreeMap<usize, Item>,
    head: Head,
    file: Upload,
    gallery: Gallery,
    calls: Vec<Call>,
    packets: Vec<Value>,
}
impl View {
    fn ask(&mut self, id: u64, request: Request) {
        self.calls.push(Call { id, request });
    }
    fn internal(&mut self, req: Request) {
        self.ask(0, req);
    }
    fn available(&self, id: u64) -> bool {
        self.ready
            && (1..=9_007_199_254_740_991).contains(&id)
            && !self.pending.contains_key(&id)
            && self.pending.len() < 128
    }
    fn picture(&mut self, id: u64, m: &Value, active: usize) -> Option<Part> {
        if !self.available(id) || m["chat"] != self.chat || !self.rows.contains_key(&self.chat) {
            return None;
        }
        let part = self.gallery.part(id, m, active)?;
        self.pending.insert(id, Value::Null);
        Some(part)
    }
    fn receive(&mut self, home: &Home, id: u64, m: &Value) -> Result<()> {
        ensure!(self.available(id), "invalid request");
        let chat = m["chat"].as_str().context("missing chat")?.to_owned();
        let r = self.rows.get(&chat).context("closed chat")?;
        let head = (chat == self.chat).then_some(&self.head);
        let mut reply = Value::Null;
        let action = match m["op"].as_str().context("missing action")? {
            "chat.open" => {
                let limit = m["limit"].as_u64().unwrap_or(120).clamp(120, 2000) as usize;
                if self.chat != chat {
                    if !self.chat.is_empty() {
                        self.internal(Request::Unwatch {
                            chat: self.chat.clone(),
                        });
                    }
                    self.chat = chat.clone();
                    self.items.clear();
                    self.gallery = Gallery::default();
                    self.head = Head::default();
                }
                self.limit = limit;
                self.ask(id, Request::Watch { chat });
                self.pending.insert(id, reply);
                return Ok(());
            }
            "unsub" if self.chat == chat => {
                self.chat.clear();
                self.head = Head::default();
                self.items.clear();
                self.gallery = Gallery::default();
                self.ask(id, Request::Unwatch { chat });
                self.pending.insert(id, reply);
                return Ok(());
            }
            "upload.part" => {
                let at = self.file.part(&chat, m)?;
                self.packets
                    .push(json!({"id":id,"part":true,"ok":true,"data":at}));
                return Ok(());
            }
            "chat.send" | "upload.send" => {
                let text = m["text"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty() && s.encode_utf16().count() <= 120000)
                    .context("invalid text")?;
                let files = self.file.finish(&chat, m, home)?;
                PhoneAction::Send(Message {
                    id: Uuid::new_v4().to_string(),
                    text: text.to_owned(),
                    files,
                    now: false,
                })
            }
            "chat.new" => {
                let next = Uuid::new_v4().to_string();
                reply = json!({"chat":next});
                PhoneAction::New(next)
            }
            "chat.stop" => PhoneAction::Stop(r.turn),
            "chat.answer" if self.chat == chat => {
                let ask = self.head.asks.first().context("no question")?;
                let answer = map::answer(ask, m).context("invalid reply")?;
                PhoneAction::Answer {
                    ask: ask.id.clone(),
                    answer,
                }
            }
            "chat.models" => {
                let a = self
                    .agents
                    .get(&r.agent)
                    .filter(|a| a.installed && a.acp.is_some() && m["agent"] == a.agent)
                    .context("unavailable agent")?;
                let model = m
                    .get("model")
                    .map(|v| v.as_str().context("invalid model"))
                    .transpose()?;
                if let Some(id) = model {
                    ensure!(
                        map::active(r, head, a).is_some_and(|m| m.id == id && m.efforts.is_empty()),
                        "unknown model"
                    );
                }
                self.ask(
                    id,
                    Request::Commands {
                        agent: r.agent.clone(),
                        folder: r.folder.clone(),
                        model: model.map(String::from),
                    },
                );
                self.pending.insert(id, reply);
                return Ok(());
            }
            "chat.access" | "chat.option" | "chat.model" => {
                let a = self.agents.get(&r.agent).context("agent unavailable")?;
                PhoneAction::Set(map::choose(r, head, a, m).context("invalid setting")?)
            }
            _ => bail!("unsupported action"),
        };
        self.ask(
            id,
            Request::PhoneDo {
                chat,
                agent: r.agent.clone(),
                expected: r.settings.clone(),
                action,
            },
        );
        self.pending.insert(id, reply);
        Ok(())
    }
    fn state(&self, r: &Row) -> Value {
        map::state(r, (self.chat == r.chat).then_some(&self.head))
    }
    fn models(&self) -> Value {
        let data: BTreeMap<_, _> = self
            .agents
            .iter()
            .map(|(id, a)| (id, map::catalogue(a)))
            .collect();
        json!({"ev":"mobile.models","data":data})
    }
    fn usage(&mut self) {
        let data: BTreeMap<_, _> = self
            .plans
            .iter()
            .map(|(agent, plan)| (agent, map::usage(plan)))
            .collect();
        self.packets.push(json!({"ev":"usage","data":data}));
    }
    fn refresh_language(&mut self) {
        if !self.plans.is_empty() {
            self.usage();
        }
        self.snapshot();
    }
    fn event(&mut self, data: Value) {
        self.packets
            .push(json!({"ev":format!("chat:{}",self.chat),"data":data}));
    }
    fn snapshot(&mut self) {
        let Some(row) = self.rows.get(&self.chat) else {
            return;
        };
        let omitted = self.items.len().saturating_sub(self.limit);
        let older = self.head.earlier
            || omitted > 0
            || self.items.first_key_value().is_some_and(|(&n, _)| n > 0);
        let items = self
            .gallery
            .snapshot(self.items.values().skip(omitted), row);
        self.event(json!({"snapshot":{"state":self.state(row),"older":older,"items":items}}));
    }
    /// Parsing Markdown and inspecting image files must not block other
    /// phones or the heartbeat of this desktop's single relay thread.
    async fn project(mut self, name: &str, russian: bool, news: Option<News>) -> Result<Self> {
        let blocking = matches!(
            news,
            None | Some(News::Chat { .. } | News::Update { .. } | News::Older { .. })
        );
        let show = move |name: &str| {
            phrases::lang::using(russian, || match news {
                Some(news) => self.news(name, news),
                None => self.refresh_language(),
            });
            self
        };
        if blocking {
            // Only the initial Rows packet uses the computer name.
            Ok(tokio::task::spawn_blocking(move || show("")).await?)
        } else {
            Ok(show(name))
        }
    }
    fn news(&mut self, name: &str, news: News) {
        match news {
            News::Reply { to, error } => {
                if let Some(data) = self.pending.remove(&to) {
                    self.packets
                        .push(json!({"id":to,"ok":error.is_none(),"data":data}));
                }
            }
            News::Agent(row) => {
                let old = self.agents.insert(row.agent.clone(), row.clone());
                if self.ready && old.as_ref() != Some(&row) {
                    self.packets.push(self.models());
                }
            }
            News::Plans { plans, .. } => {
                self.plans = plans;
                self.usage();
            }
            News::Rows { rows, gone, .. } => {
                for id in gone {
                    self.rows.remove(&id);
                    if id == self.chat {
                        self.chat.clear();
                        self.items.clear();
                        self.gallery = Gallery::default();
                        self.head = Head::default();
                    }
                    self.packets
                        .push(json!({"ev":"chats","data":{"one":{"id":id,"open":0}}}));
                }
                for row in rows {
                    if self.chat == row.chat
                        && self
                            .rows
                            .get(&row.chat)
                            .is_some_and(|old| old.folder != row.folder)
                    {
                        self.gallery = Gallery::default();
                    }
                    if self.ready {
                        let state = self.state(&row);
                        self.packets
                            .push(json!({"ev":"chats","data":{"one":state}}));
                        // The open chat renders controls from its own subscription.
                        if self.chat == row.chat
                            && self.rows.get(&row.chat).is_some_and(|old| {
                                old.settings != row.settings || old.agent != row.agent
                            })
                        {
                            self.event(json!({"state":state}));
                        }
                    }
                    self.rows.insert(row.chat.clone(), row);
                }
                if !self.ready {
                    self.ready = true;
                    let data: Vec<_> = self.rows.values().map(|r| self.state(r)).collect();
                    let platform = if cfg!(target_os = "macos") {
                        "darwin"
                    } else {
                        std::env::consts::OS
                    };
                    self.packets.push(json!({"id":0,"ok":true,"computer":{"name":name,"platform":platform},"data":data}));
                    self.packets.push(self.models());
                }
            }
            News::Chat {
                chat,
                start,
                items,
                head,
            } if chat == self.chat => {
                self.head = *head;
                self.items = (start..).zip(items).collect();
                let count = self.limit.saturating_sub(self.items.len());
                // Only an explicit request to go back may open the part
                // of a large record that has not been counted yet.
                let count = if self.head.earlier && self.limit > 120 {
                    count
                } else {
                    count.min(start)
                };
                if count > 0 {
                    self.internal(Request::Older {
                        chat,
                        before: start,
                        count,
                    });
                } else {
                    self.snapshot();
                }
            }
            News::Counted { chat, added } if chat == self.chat => {
                self.head.earlier = false;
                self.items = std::mem::take(&mut self.items)
                    .into_iter()
                    .map(|(place, item)| (place + added, item))
                    .collect();
            }
            News::Older { chat, start, items } if chat == self.chat => {
                for (n, item) in (start..).zip(items) {
                    self.items.entry(n).or_insert(item);
                }
                self.snapshot();
            }
            News::Update { chat, update } if chat == self.chat => {
                let changed = update.head.is_some();
                if let Some(h) = update.head {
                    self.head = h;
                }
                if let Some(n) = update.cut {
                    self.items.split_off(&n);
                }
                let mut edits = BTreeSet::new();
                for (n, item) in update.items {
                    edits.insert(n);
                    self.items.insert(n, item);
                }
                for g in update.grown {
                    if let Some(talk::Body::Text { text } | talk::Body::Thought { text }) =
                        self.items.get_mut(&g.place).map(|i| &mut i.body)
                    {
                        text.push_str(&g.more);
                        edits.insert(g.place);
                    }
                }
                let reset = update.cut.is_some() || self.items.len() > 2000;
                while self.items.len() > 2000 {
                    self.items.pop_first();
                }
                if reset {
                    self.snapshot();
                } else {
                    for n in edits {
                        if let Some(item) = self.items.get(&n)
                            && let Some(row) = self.rows.get(&self.chat)
                        {
                            let item = self.gallery.item(item, row);
                            self.event(json!({"item":item}));
                        }
                    }
                    if changed && let Some(row) = self.rows.get(&self.chat) {
                        self.event(json!({"state":self.state(row)}));
                    }
                }
            }
            _ => {}
        }
    }
}

async fn run(
    home: &Home,
    name: String,
    tag: Uuid,
    output: &mpsc::Sender<Output>,
    mut input: mpsc::Receiver<String>,
    mut language: watch::Receiver<Option<bool>>,
) -> Result<()> {
    let socket = tokio::net::UnixStream::connect(home.engine()?).await?;
    let (reader, mut writer) = socket.into_split();
    let mut reader = BufReader::new(reader);
    let mut state = View::default();
    let mut photos = tokio::task::JoinSet::<(Part, Option<Value>)>::new();
    let mut buf = Vec::new();
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    state.internal(Request::Hello { version: VERSION });
    state.internal(Request::Language {
        version: VERSION,
        choice: None,
        initial: false,
    });
    // A window knows the effective language even on WSL. Without a
    // window the engine's persisted preference is still available.
    let mut russian = language.borrow_and_update().unwrap_or_default();
    loop {
        for call in state.calls.drain(..) {
            let mut line = serde_json::to_vec(&call)?;
            line.push(b'\n');
            writer.write_all(&line).await?;
        }
        if !state.packets.is_empty() {
            let data = serde_json::to_string(&state.packets)?;
            ensure!(data.len() <= 4_000_000, "slow phone");
            state.packets.clear();
            output
                .send(Output {
                    tag,
                    data: Some(data),
                })
                .await
                .map_err(|_| anyhow::anyhow!("closed"))?;
        }
        let mut limited = (&mut reader).take((64 * 1024 * 1024 - buf.len()) as u64);
        tokio::select! {
            _=tick.tick()=>state.file.expire(),
            ready=language.changed()=>{
                ready?;
                let next=*language.borrow_and_update();
                if let Some(ru)=next && ru!=russian{
                    russian=ru;
                    state=state.project(&name,russian,None).await?;
                }
            }
            Some(result)=photos.join_next(),if !photos.is_empty()=>{
                let (part,data)=result?;
                let (id,reply)=part.reply(&state.gallery,data);
                state.pending.remove(&id);
                state.packets.push(reply);
            }
            text=input.recv()=>{
                let Some(text)=text else {break};
                let m:Value=serde_json::from_str(&text)?;
                if m["ack"]==1 {continue;}
                let id=m["id"].as_u64().context("missing id")?;
                if m["op"]=="picture.part" {
                    if let Some(part)=state.picture(id,&m,photos.len()){
                        photos.spawn_blocking(move||part.read());
                    } else {
                        state.packets.push(json!({"id":id,"part":true,"ok":false}));
                    }
                    continue;
                }
                // Keep disk writes and large attachment decoding off the shared
                // relay thread. The engine request is sent only if this chat
                // is still connected when the work completes.
                let failed = if m["op"]=="upload.send" || m["op"]=="upload.part" || m.get("upload").is_some(){
                    let root=home.clone();
                    let (next, failed)=tokio::task::spawn_blocking(move||{
                        let failed=state.receive(&root,id,&m).is_err();
                        (state,failed)
                    }).await?;
                    state=next;
                    failed
                } else {
                    state.receive(home,id,&m).is_err()
                };
                if failed {state.packets.push(json!({"id":id,"ok":false}));}
            }
            n=limited.read_until(b'\n',&mut buf)=>{
                ensure!(n?>0 && buf.last()==Some(&b'\n'),"engine disconnected");
                let news=serde_json::from_slice(&buf)?;
                if let News::Language{choice}=news {
                    let ru=choice==talk::wire::Language::Ru;
                    if language.borrow().is_none() && russian!=ru {
                        russian=ru;
                        state=state.project(&name,russian,None).await?;
                    }
                } else {
                    state=state.project(&name,russian,Some(news)).await?;
                }
                buf.clear();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use talk::{Body, Grown, Update};
    fn make(n: usize) -> Item {
        Item {
            id: n.to_string(),
            at: 1,
            end: None,
            over: false,
            body: Body::Text {
                text: n.to_string(),
            },
        }
    }
    #[test]
    fn phone_picture_access_ends_with_the_view_that_offered_it() -> Result<()> {
        let home = super::super::tests::Sandbox::new();
        let folder = home.0.path();
        image::RgbImage::new(1, 1).save(folder.join("shop.png"))?;
        let row = |id: &str| Row {
            chat: id.into(),
            opened: 1,
            folder: folder.to_string_lossy().into(),
            ..Default::default()
        };
        let mut picture = make(5);
        picture.body = Body::Text {
            text: "![Cover](shop.png)".into(),
        };
        for reason in ["switch", "unsub", "closed", "changed"] {
            let mut view = View::default();
            view.news(
                "Shop",
                News::Rows {
                    revision: [1, 1],
                    rows: vec![row("a"), row("b")],
                    gone: vec![],
                },
            );
            view.receive(&home.0, 1, &json!({"op":"chat.open","chat":"a"}))?;
            view.news(
                "Shop",
                News::Chat {
                    chat: "a".into(),
                    start: 0,
                    items: vec![picture.clone()],
                    head: Box::default(),
                },
            );
            let shown = &view.packets.last().unwrap()["data"]["snapshot"]["items"][0];
            let key = shown["mobilePictures"][0]["key"].as_str().unwrap();
            let request = json!({"op":"picture.part","chat":"a","item":"5","offset":0,"key":key});
            let mut other = request.clone();
            other["chat"] = json!("b");
            assert!(view.picture(2, &other, 0).is_none());
            assert!(view.picture(0, &request, 0).is_none());
            let (part, data) = view.picture(2, &request, 0).unwrap().read();
            assert!(view.picture(2, &request, 1).is_none());
            assert!(data.is_some());
            match reason {
                "switch" => view.receive(&home.0, 3, &json!({"op":"chat.open","chat":"b"}))?,
                "unsub" => view.receive(&home.0, 3, &json!({"op":"unsub","chat":"a"}))?,
                "closed" => view.news(
                    "Shop",
                    News::Rows {
                        revision: [1, 2],
                        rows: vec![],
                        gone: vec!["a".into()],
                    },
                ),
                _ => view.news(
                    "Shop",
                    News::Update {
                        chat: "a".into(),
                        update: Box::new(Update {
                            items: vec![(0, make(5))],
                            ..Default::default()
                        }),
                    },
                ),
            }
            assert!(view.picture(4, &request, 0).is_none());
            let (_, reply) = part.reply(&view.gallery, data);
            assert_eq!(reply["ok"], false);
            assert!(reply["data"].is_null());
        }
        Ok(())
    }

    #[test]
    fn phone_limits_follow_the_desktop_and_hide_provider_diagnostics() {
        use talk::{Limit, Plan, Stretch};
        let plan = Plan {
            limits: vec![
                Limit {
                    span: Stretch::Hours(5),
                    used: 42.,
                    ..Default::default()
                },
                Limit {
                    span: Stretch::Week,
                    model: Some("Big".into()),
                    used: 96.,
                    ..Default::default()
                },
                Limit {
                    vague: true,
                    used: 100.,
                    ..Default::default()
                },
            ],
            error: Some("not logged in: private data".into()),
            ..Default::default()
        };
        assert_eq!(plan.left(), Some(58));
        let mut v = View::default();
        phrases::lang::using(false, || {
            v.news(
                "Shop",
                News::Plans {
                    plans: vec![("agent".into(), plan)],
                    asking: false,
                },
            )
        });
        let data = &v.packets[0]["data"]["agent"];
        assert_eq!(data["windows"][0]["plan"], true);
        assert_eq!(data["windows"][1]["plan"], false);
        assert_eq!(data["windows"][2]["plan"], false);
        assert_eq!(data["windows"][1]["name"], "Big · Week");
        assert_eq!(data["error"], "Sign in on the computer");
        phrases::lang::using(true, || v.refresh_language());
        assert_eq!(
            v.packets[1]["data"]["agent"]["windows"][1]["name"],
            "Big · Неделя"
        );
        assert_eq!(
            v.packets[1]["data"]["agent"]["error"],
            "Войдите в аккаунт на компьютере"
        );
        for (error, expected) in [
            ("timed out: private data", "The agent did not reply"),
            ("private data", "Limits unavailable"),
        ] {
            v.plans[0].1.error = Some(error.into());
            phrases::lang::using(false, || v.usage());
            assert_eq!(
                v.packets.last().unwrap()["data"]["agent"]["error"],
                expected
            );
        }
        assert!(
            !serde_json::to_string(&v.packets)
                .unwrap()
                .contains("private data")
        );
    }
    #[test]
    fn phone_controls_refresh_on_settings_only_changes() -> Result<()> {
        let home = super::super::tests::Sandbox::new();
        let mut v = View::default();
        let mut row = Row {
            chat: "a".into(),
            opened: 1,
            agent: "codex".into(),
            ..Default::default()
        };
        let rows = |revision, row| News::Rows {
            revision: [1, revision],
            rows: vec![row],
            gone: vec![],
        };
        v.news("shop", rows(1, row.clone()));
        v.receive(&home.0, 1, &json!({"op":"chat.open","chat":"a"}))?;
        v.news(
            "shop",
            News::Chat {
                chat: "a".into(),
                start: 0,
                items: vec![],
                head: Box::default(),
            },
        );
        v.packets.clear();
        row.settings.access = Some(talk::Access::Plan);
        row.settings.model = Some("small".into());
        v.news("shop", rows(2, row.clone()));
        assert_eq!(v.packets[1]["ev"], "chat:a");
        assert_eq!(v.packets[1]["data"]["state"]["mode"], "plan");
        assert_eq!(v.packets[1]["data"]["state"]["model"], "small");
        v.packets.clear();
        row.opened = 2;
        v.news("shop", rows(3, row.clone()));
        row.chat = "b".into();
        v.news("shop", rows(4, row.clone()));
        row.settings.access = None;
        v.news("shop", rows(5, row));
        assert_eq!(v.packets.len(), 3);
        assert!(v.packets.iter().all(|p| p["ev"] == "chats"));
        Ok(())
    }
    #[test]
    fn phone_waits_for_the_reader_before_opening_a_large_file() -> Result<()> {
        let home = super::super::tests::Sandbox::new();
        let mut v = View::default();
        v.news(
            "shop",
            News::Rows {
                revision: [1, 1],
                rows: vec![Row {
                    chat: "a".into(),
                    opened: 1,
                    agent: "claude".into(),
                    ..Default::default()
                }],
                gone: vec![],
            },
        );
        let page = || News::Chat {
            chat: "a".into(),
            start: 0,
            items: (130..150).map(make).collect(),
            head: Box::new(Head {
                earlier: true,
                ..Head::default()
            }),
        };
        v.receive(&home.0, 1, &json!({"op":"chat.open","chat":"a"}))?;
        let sent = v.calls.len();
        v.news("shop", page());
        assert_eq!(v.calls.len(), sent);
        let short = &v.packets.last().unwrap()["data"]["snapshot"];
        assert_eq!(short["older"], true);
        assert_eq!(short["items"][0]["id"], "130");
        v.receive(
            &home.0,
            2,
            &json!({"op":"chat.open","chat":"a","limit":240}),
        )?;
        v.news("shop", page());
        assert!(matches!(
            v.calls.last().unwrap().request,
            Request::Older {
                before: 0,
                count: 220,
                ..
            }
        ));
        v.news(
            "shop",
            News::Counted {
                chat: "a".into(),
                added: 130,
            },
        );
        v.news(
            "shop",
            News::Older {
                chat: "a".into(),
                start: 0,
                items: (0..130).map(make).collect(),
            },
        );
        let whole = &v.packets.last().unwrap()["data"]["snapshot"];
        assert_eq!(whole["older"], false);
        assert_eq!(whole["items"].as_array().unwrap().len(), 150);
        assert_eq!(whole["items"][0]["id"], "0");
        assert_eq!(whole["items"][149]["id"], "149");
        Ok(())
    }

    #[test]
    fn phone_watch_limits_updates_and_closed_chats() -> Result<()> {
        let home = super::super::tests::Sandbox::new();
        let mut v = View::default();
        let open = json!({"op":"chat.open","chat":"a"});
        assert!(v.receive(&home.0, 1, &open).is_err());
        let row = Row {
            chat: "a".into(),
            opened: 1,
            agent: "codex".into(),
            ..Default::default()
        };
        v.news(
            "shop",
            News::Rows {
                revision: [1, 1],
                rows: vec![row],
                gone: vec![],
            },
        );
        v.packets.clear();
        for m in [
            json!({"op":"phone","chat":"a"}),
            json!({"op":"file.read","chat":"a","path":"items"}),
            json!({"op":"settings","chat":"a"}),
            json!({"op":"updates","chat":"a"}),
            json!({"op":"chat.new","chat":"missing"}),
            json!({"op":"chat.send","chat":"a","text":"😀".repeat(60001)}),
        ] {
            assert!(v.receive(&home.0, 1, &m).is_err());
        }
        assert!(v.calls.is_empty());
        v.receive(&home.0, 1, &open)?;
        assert!(v.receive(&home.0, 1, &open).is_err());
        let mut head = Head::default();
        head.queue.push(Message {
            id: "q".into(),
            text: "queued".into(),
            files: vec!["/w/shop/private".into()],
            now: false,
        });
        v.news(
            "shop",
            News::Chat {
                chat: "a".into(),
                start: 20,
                items: (20..150).map(make).collect(),
                head: Box::new(head),
            },
        );
        let s = &v.packets.last().unwrap()["data"]["snapshot"];
        assert_eq!(s["items"].as_array().unwrap().len(), 120);
        assert_eq!(s["items"][0]["id"], "30");
        assert_eq!(s["older"], true);
        assert_eq!(s["state"]["queue"][0]["text"], "queued");
        assert!(!s.to_string().contains("private"));
        v.news(
            "shop",
            News::Update {
                chat: "a".into(),
                update: Box::new(Update {
                    grown: vec![Grown {
                        place: 149,
                        more: "!".into(),
                    }],
                    ..Default::default()
                }),
            },
        );
        assert_eq!(v.packets.last().unwrap()["data"]["item"]["text"], "149!");
        v.news(
            "shop",
            News::Update {
                chat: "a".into(),
                update: Box::new(Update {
                    cut: Some(145),
                    ..Default::default()
                }),
            },
        );
        assert_eq!(
            v.packets.last().unwrap()["data"]["snapshot"]["items"][119]["id"],
            "144"
        );
        v.receive(
            &home.0,
            2,
            &json!({"op":"chat.open","chat":"a","limit":50000}),
        )?;
        assert_eq!(v.limit, 2000);
        v.news(
            "shop",
            News::Chat {
                chat: "a".into(),
                start: 20,
                items: (20..150).map(make).collect(),
                head: Box::default(),
            },
        );
        assert!(matches!(
            v.calls.last().unwrap().request,
            Request::Older { before: 20, .. }
        ));
        v.news(
            "shop",
            News::Older {
                chat: "a".into(),
                start: 0,
                items: (0..20).map(make).collect(),
            },
        );
        assert_eq!(
            v.packets.last().unwrap()["data"]["snapshot"]["older"],
            false
        );
        v.news(
            "shop",
            News::Rows {
                revision: [1, 2],
                rows: vec![],
                gone: vec!["a".into()],
            },
        );
        assert!(v.chat.is_empty() && v.items.is_empty());
        assert!(v.receive(&home.0, 3, &open).is_err());
        Ok(())
    }
}
