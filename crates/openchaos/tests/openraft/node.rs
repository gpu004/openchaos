//! One openraft node: its requests over TCP, its log on disk, and in memory the writes it applied.

#![expect(clippy::unwrap_used, reason = "a poisoned lock should fail the test")]
#![expect(clippy::unreachable, reason = "snapshots are off")]
#![expect(
    clippy::unused_async_trait_impl,
    reason = "openraft's traits are async"
)]
#![expect(
    clippy::disallowed_types,
    reason = "openraft shares its storage between tasks"
)]

use core::fmt::Debug;
use core::future::Future;
use core::ops::RangeBounds;
use core::time::Duration;
use futures::{Stream, TryStreamExt};
use openchaos::turmoil::fs::shim::std::fs::{self, File, OpenOptions};
use openchaos::turmoil::net::{TcpListener, TcpStream};
use openraft::alias::{EntryOf, LogIdOf, SnapshotMetaOf, SnapshotOf, StoredMembershipOf, VoteOf};
use openraft::errors::{RPCError, ReplicationClosed, StreamingError, Unreachable};
use openraft::network::{RPCOption, RaftNetworkFactory, RaftNetworkV2};
use openraft::raft::{
    AppendEntriesRequest, AppendEntriesResponse, SnapshotResponse, VoteRequest, VoteResponse,
};
use openraft::storage::{
    EntryResponder, IOFlushed, LogState, RaftLogReader, RaftLogStorage, RaftSnapshotBuilder,
    RaftStateMachine,
};
use openraft::{BasicNode, Config, EntryPayload, ReadPolicy, SnapshotPolicy};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::time::{sleep, timeout};

pub(crate) const NODES: [&str; 3] = ["n0", "n1", "n2"];
const LOG: &str = "/log";
const FLUSH: Duration = Duration::from_millis(5);

openraft::declare_raft_types!(pub(crate) Types: D = u64, R = (), Node = BasicNode);
type Raft = openraft::Raft<Types, Applied>;

#[derive(Serialize, Deserialize)]
pub(crate) enum Request {
    Append(AppendEntriesRequest<Types>),
    Vote(VoteRequest<Types>),
    Write(u64),
    Read(Consistency),
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) enum Consistency {
    /// Whatever this node has.
    Local,
    /// Whatever this node has, if it believes it leads.
    Leader,
    /// Up to date: a majority confirms the leader first.
    Linearizable,
}

pub(crate) async fn call<T: DeserializeOwned>(node: &str, request: &Request) -> io::Result<T> {
    let mut stream = BufReader::new(TcpStream::connect((node, 80)).await?);
    let mut line = serde_json::to_string(request)?;
    line.push('\n');
    stream.write_all(line.as_bytes()).await?;
    line.clear();
    stream.read_line(&mut line).await?;
    Ok(serde_json::from_str(&line)?)
}

async fn answer(raft: Raft, applied: Applied, stream: TcpStream) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    let mut line = String::new();
    stream.read_line(&mut line).await?;
    let failed = io::Error::other::<Box<dyn core::error::Error + Send + Sync>>;
    let mut reply = match serde_json::from_str(&line)? {
        Request::Append(rpc) => serde_json::to_string(
            &raft
                .append_entries(rpc)
                .await
                .map_err(|e| failed(e.into()))?,
        ),
        Request::Vote(rpc) => {
            serde_json::to_string(&raft.vote(rpc).await.map_err(|e| failed(e.into()))?)
        }
        Request::Write(id) => {
            raft.client_write(id).await.map_err(|e| failed(e.into()))?;
            serde_json::to_string(&())
        }
        Request::Read(consistency) => {
            if consistency == Consistency::Leader && !raft.is_leader() {
                return Err(io::ErrorKind::NotConnected.into());
            }
            if consistency == Consistency::Linearizable {
                raft.ensure_linearizable(ReadPolicy::ReadIndex)
                    .await
                    .map_err(|e| failed(e.into()))?;
            }
            serde_json::to_string(&applied.lock().writes)
        }
    }?;
    reply.push('\n');
    stream.write_all(reply.as_bytes()).await
}

struct Peer(String);

impl Peer {
    async fn call<T: DeserializeOwned>(
        &self,
        request: Request,
        option: RPCOption,
    ) -> Result<T, RPCError<Types>> {
        match timeout(option.soft_ttl(), call(&self.0, &request)).await {
            Ok(reply) => reply.map_err(|error| Unreachable::new(&error).into()),
            Err(late) => Err(Unreachable::new(&late).into()),
        }
    }
}

struct Network;

impl RaftNetworkFactory<Types> for Network {
    type Network = Peer;
    async fn new_client(&mut self, _: u64, node: &BasicNode) -> Peer {
        Peer(node.addr.clone())
    }
}

impl RaftNetworkV2<Types> for Peer {
    type SnapshotData = ();
    async fn append_entries(
        &mut self,
        rpc: AppendEntriesRequest<Types>,
        option: RPCOption,
    ) -> Result<AppendEntriesResponse<Types>, RPCError<Types>> {
        self.call(Request::Append(rpc), option).await
    }
    async fn vote(
        &mut self,
        rpc: VoteRequest<Types>,
        option: RPCOption,
    ) -> Result<VoteResponse<Types>, RPCError<Types>> {
        self.call(Request::Vote(rpc), option).await
    }
    async fn full_snapshot(
        &mut self,
        _: VoteOf<Types>,
        _: SnapshotOf<Types, ()>,
        _: impl Future<Output = ReplicationClosed> + Send + 'static,
        _: RPCOption,
    ) -> Result<SnapshotResponse<Types>, StreamingError<Types>> {
        unreachable!("snapshots are off")
    }
}

#[derive(Serialize, Deserialize)]
enum Record {
    Append(Vec<EntryOf<Types>>),
    TruncateAfter(Option<LogIdOf<Types>>),
    Vote(VoteOf<Types>),
}

#[derive(Default)]
struct Log {
    entries: BTreeMap<u64, EntryOf<Types>>,
    vote: Option<VoteOf<Types>>,
}

impl Log {
    fn apply(&mut self, record: Record) {
        match record {
            Record::Append(new) => {
                self.entries
                    .extend(new.into_iter().map(|entry| (entry.log_id.index, entry)));
            }
            Record::TruncateAfter(last) => {
                self.entries.split_off(&last.map_or(0, |id| id.index + 1));
            }
            Record::Vote(vote) => self.vote = Some(vote),
        }
    }
}

#[derive(Clone)]
struct Disk {
    file: Arc<File>,
    log: Arc<Mutex<Log>>,
}

impl Disk {
    fn open() -> io::Result<Self> {
        let mut log = Log::default();
        for line in fs::read_to_string(LOG).unwrap_or_default().lines() {
            log.apply(serde_json::from_str(line)?);
        }
        let file = OpenOptions::new().create(true).append(true).open(LOG)?;
        fs::sync_dir("/")?;
        Ok(Self {
            file: Arc::new(file),
            log: Arc::new(Mutex::new(log)),
        })
    }

    fn write(&self, record: Record) -> io::Result<()> {
        let mut line = serde_json::to_vec(&record)?;
        line.push(b'\n');
        self.file.try_clone()?.write_all(&line)?;
        self.log.lock().unwrap().apply(record);
        Ok(())
    }
}

impl RaftLogReader<Types> for Disk {
    async fn try_get_log_entries<R: RangeBounds<u64> + Clone + Debug + Send>(
        &mut self,
        range: R,
    ) -> io::Result<Vec<EntryOf<Types>>> {
        let log = self.log.lock().unwrap();
        Ok(log
            .entries
            .range(range)
            .map(|(_, entry)| entry.clone())
            .collect())
    }
    async fn read_vote(&mut self) -> io::Result<Option<VoteOf<Types>>> {
        Ok(self.log.lock().unwrap().vote)
    }
}

impl RaftLogStorage<Types> for Disk {
    type LogReader = Self;
    async fn get_log_state(&mut self) -> io::Result<LogState<Types>> {
        let last = self
            .log
            .lock()
            .unwrap()
            .entries
            .values()
            .next_back()
            .map(|entry| entry.log_id);
        Ok(LogState {
            last_purged_log_id: None,
            last_log_id: last,
        })
    }
    async fn get_log_reader(&mut self) -> Self {
        self.clone()
    }
    async fn save_vote(&mut self, vote: &VoteOf<Types>) -> io::Result<()> {
        self.write(Record::Vote(*vote))?;
        self.file.sync_all()
    }
    async fn append<I>(&mut self, entries: I, flushed: IOFlushed<Types>) -> io::Result<()>
    where
        I: IntoIterator<Item = EntryOf<Types>> + Send,
    {
        self.write(Record::Append(entries.into_iter().collect()))?;
        let file = Arc::clone(&self.file);
        tokio::spawn(async move {
            sleep(FLUSH).await;
            flushed.io_completed(file.sync_all());
        });
        Ok(())
    }
    async fn truncate_after(&mut self, last: Option<LogIdOf<Types>>) -> io::Result<()> {
        self.write(Record::TruncateAfter(last))
    }
    async fn purge(&mut self, _: LogIdOf<Types>) -> io::Result<()> {
        unreachable!("snapshots are off")
    }
}

#[derive(Clone, Default)]
struct Applied(Arc<Mutex<AppliedState>>);

#[derive(Default)]
struct AppliedState {
    last: Option<LogIdOf<Types>>,
    membership: StoredMembershipOf<Types>,
    writes: Vec<u64>,
}

impl Applied {
    fn lock(&self) -> MutexGuard<'_, AppliedState> {
        self.0.lock().unwrap()
    }
}

impl RaftStateMachine<Types> for Applied {
    type SnapshotData = ();
    type SnapshotBuilder = Self;
    async fn applied_state(
        &mut self,
    ) -> io::Result<(Option<LogIdOf<Types>>, StoredMembershipOf<Types>)> {
        let state = self.lock();
        Ok((state.last, state.membership.clone()))
    }
    async fn apply<S>(&mut self, mut entries: S) -> io::Result<()>
    where
        S: Stream<Item = io::Result<EntryResponder<Types>>> + Unpin + Send,
    {
        while let Some((entry, responder)) = entries.try_next().await? {
            let mut state = self.lock();
            state.last = Some(entry.log_id);
            match entry.payload {
                EntryPayload::Blank => {}
                EntryPayload::Normal(id) => state.writes.push(id),
                EntryPayload::Membership(members) => {
                    state.membership = StoredMembershipOf::<Types>::new(state.last, members);
                }
            }
            if let Some(responder) = responder {
                responder.send(());
            }
        }
        Ok(())
    }
    async fn get_snapshot_builder(&mut self) -> Self {
        self.clone()
    }
    async fn install_snapshot(&mut self, _: &SnapshotMetaOf<Types>, (): ()) -> io::Result<()> {
        unreachable!("snapshots are off")
    }
    async fn get_current_snapshot(&mut self) -> io::Result<Option<SnapshotOf<Types, ()>>> {
        Ok(None)
    }
}

impl RaftSnapshotBuilder<Types> for Applied {
    type SnapshotData = ();
    async fn build_snapshot(&mut self) -> io::Result<SnapshotOf<Types, ()>> {
        unreachable!("snapshots are off")
    }
}

pub(crate) async fn node(id: u64, leader_restore: bool) -> turmoil::Result {
    let config = Config {
        heartbeat_interval: 100,
        election_timeout_min: 300,
        election_timeout_max: 600,
        snapshot_policy: SnapshotPolicy::Never,
        enable_leader_restore: Some(leader_restore),
        ..Config::default()
    };
    let listener = TcpListener::bind("0.0.0.0:80").await?;
    let applied = Applied::default();
    let raft = Raft::new(
        id,
        Arc::new(config.validate()?),
        Network,
        Disk::open()?,
        applied.clone(),
    )
    .await?;
    if id == 0 && !raft.is_initialized().await? {
        let members = (0..).zip(NODES.map(BasicNode::new));
        raft.initialize(members.collect::<BTreeMap<u64, _>>())
            .await?;
    }
    loop {
        let (stream, _) = listener.accept().await?;
        let (raft, applied) = (raft.clone(), applied.clone());
        tokio::spawn(async move {
            drop(answer(raft, applied, stream).await);
        });
    }
}
