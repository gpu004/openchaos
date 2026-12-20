//! A 3-node replicated KV store. Node 0 leads, nodes 1 and 2 follow. The leader keeps its
//! log in memory and rebuilds it from the followers after a crash, so a write is safe once
//! one follower has it. Followers forward client writes to the leader,
//! which replicates in batches every 20 ticks. `Ack::Early` acknowledges writes before that and loses them.

use core::fmt;
use core::str::FromStr;
use openchaos::{Cluster, Ctx, Node, NodeId, Settled};
use std::collections::BTreeMap;

const LEADER: NodeId = NodeId::new(0);
const FOLLOWERS: [NodeId; 2] = [NodeId::new(1), NodeId::new(2)];
const BATCH: u64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Put {
    pub(crate) key: u8,
    pub(crate) value: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct WriteId {
    epoch: u64,
    index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Write {
    id: WriteId,
    put: Put,
}

#[derive(Debug, Clone)]
pub(crate) enum Msg {
    Put(Put),
    Recover {
        epoch: u64,
    },
    Log {
        epoch: u64,
        log_epoch: u64,
        log: Vec<Write>,
    },
    Append {
        epoch: u64,
        log: Vec<Write>,
    },
    Stored {
        epoch: u64,
        len: usize,
    },
}

impl From<Put> for Msg {
    fn from(put: Put) -> Self {
        Self::Put(put)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ack {
    Early,
    Replicated,
}

#[derive(Debug)]
pub(crate) struct Leader {
    ack: Ack,
    epoch: u64,
    log: Vec<Write>,
    recovering: Option<BTreeMap<NodeId, (u64, Vec<Write>)>>,
    stored: BTreeMap<NodeId, usize>,
    pending: Vec<WriteId>,
    ticking: bool,
    acked: Vec<WriteId>,
}

#[derive(Debug, Default)]
pub(crate) struct Follower {
    promised: u64,
    log_epoch: u64,
    log: Vec<Write>,
}

#[derive(Debug)]
pub(crate) enum Replica {
    Leader(Box<Leader>),
    Follower(Follower),
}

impl Leader {
    fn new(ack: Ack) -> Self {
        Self {
            ack,
            epoch: 0,
            log: Vec::new(),
            recovering: None,
            stored: BTreeMap::new(),
            pending: Vec::new(),
            ticking: false,
            acked: Vec::new(),
        }
    }

    fn put(&mut self, ctx: &mut Ctx<'_, Msg>, put: Put) {
        if self.recovering.is_some() {
            return;
        }
        let id = WriteId {
            epoch: self.epoch,
            index: self.log.len(),
        };
        self.log.push(Write { id, put });
        match self.ack {
            Ack::Early => self.acked.push(id),
            Ack::Replicated => self.pending.push(id),
        }
        self.arm(ctx);
    }

    fn broadcast(&mut self, ctx: &mut Ctx<'_, Msg>) {
        let epoch = self.epoch;
        for to in FOLLOWERS {
            if self.recovering.is_some() {
                ctx.send(to, Msg::Recover { epoch });
            } else if self.stored.get(&to).copied().unwrap_or(0) < self.log.len() {
                let log = self.log.clone();
                ctx.send(to, Msg::Append { epoch, log });
            }
        }
        self.arm(ctx);
    }

    fn arm(&mut self, ctx: &mut Ctx<'_, Msg>) {
        if !self.ticking {
            self.ticking = true;
            ctx.set_timer(BATCH, 0);
        }
    }

    fn tick(&mut self, ctx: &mut Ctx<'_, Msg>) {
        self.ticking = false;
        let behind = FOLLOWERS
            .iter()
            .any(|f| self.stored.get(f).copied().unwrap_or(0) < self.log.len());
        if self.recovering.is_some() || behind {
            self.broadcast(ctx);
        }
    }

    fn on_log(&mut self, ctx: &mut Ctx<'_, Msg>, from: NodeId, log_epoch: u64, log: Vec<Write>) {
        let Some(replies) = &mut self.recovering else {
            return;
        };
        replies.insert(from, (log_epoch, log));
        if replies.len() < FOLLOWERS.len() {
            return;
        }
        let newest = replies
            .values()
            .max_by_key(|(log_epoch, log)| (*log_epoch, log.len()));
        self.log = newest.map_or_default(|(_, log)| log.clone());
        self.recovering = None;
        self.broadcast(ctx);
    }

    fn on_stored(&mut self, from: NodeId, len: usize) {
        self.stored.insert(from, len);
        let (safe, waiting): (Vec<WriteId>, Vec<WriteId>) =
            self.pending.iter().partition(|id| id.index < len);
        self.pending = waiting;
        self.acked.extend(safe);
    }
}

impl Follower {
    fn on_message(&mut self, ctx: &mut Ctx<'_, Msg>, from: NodeId, msg: Msg) {
        match msg {
            Msg::Recover { epoch } if epoch >= self.promised => {
                self.promised = epoch;
                let (log_epoch, log) = (self.log_epoch, self.log.clone());
                ctx.send(
                    from,
                    Msg::Log {
                        epoch,
                        log_epoch,
                        log,
                    },
                );
            }
            Msg::Append { epoch, log } if epoch >= self.promised => {
                if (epoch, log.len()) > (self.log_epoch, self.log.len()) {
                    self.promised = epoch;
                    self.log_epoch = epoch;
                    self.log = log;
                }
                if self.log_epoch == epoch {
                    let len = self.log.len();
                    ctx.send(from, Msg::Stored { epoch, len });
                }
            }
            _ => {}
        }
    }
}

impl Node for Replica {
    type Msg = Msg;

    fn on_start(&mut self, _ctx: &mut Ctx<'_, Msg>) {}

    fn on_request(&mut self, ctx: &mut Ctx<'_, Msg>, msg: Msg) {
        match (self, msg) {
            (Self::Leader(leader), Msg::Put(put)) => leader.put(ctx, put),
            (Self::Follower(_), msg) => ctx.send(LEADER, msg),
            (Self::Leader(_), _) => {}
        }
    }

    fn on_message(&mut self, ctx: &mut Ctx<'_, Msg>, from: NodeId, msg: Msg) {
        match self {
            Self::Follower(follower) => follower.on_message(ctx, from, msg),
            Self::Leader(leader) => match msg {
                Msg::Put(put) => leader.put(ctx, put),
                Msg::Log {
                    epoch,
                    log_epoch,
                    log,
                } if epoch == leader.epoch => leader.on_log(ctx, from, log_epoch, log),
                Msg::Stored { epoch, len } if epoch == leader.epoch => leader.on_stored(from, len),
                _ => {}
            },
        }
    }

    fn on_timer(&mut self, ctx: &mut Ctx<'_, Msg>, _tag: u64) {
        if let Self::Leader(leader) = self {
            leader.tick(ctx);
        }
    }

    fn on_crash(&mut self) {
        if let Self::Leader(leader) = self {
            **leader = Leader {
                epoch: leader.epoch + 1,
                recovering: Some(BTreeMap::new()),
                acked: core::mem::take(&mut leader.acked),
                ..Leader::new(leader.ack)
            };
        }
    }

    fn on_restart(&mut self, ctx: &mut Ctx<'_, Msg>) {
        if let Self::Leader(leader) = self {
            leader.broadcast(ctx);
        }
    }
}

pub(crate) fn replicas(ack: Ack) -> Vec<Replica> {
    let followers = FOLLOWERS.map(|_| Replica::Follower(Follower::default()));
    core::iter::once(Replica::Leader(Box::new(Leader::new(ack))))
        .chain(followers)
        .collect()
}

pub(crate) fn no_acked_write_lost(
    cluster: &Cluster<Replica>,
    settled: Settled,
) -> Result<(), String> {
    if settled == Settled::Running {
        return Err("replication never finished".to_owned());
    }
    let mut nodes = cluster.ids().map(|id| cluster.node(id));
    let Some(Replica::Leader(leader)) = nodes.next() else {
        return Err("node 0 is not the leader".to_owned());
    };
    let logs: Vec<&[Write]> = core::iter::once(leader.log.as_slice())
        .chain(nodes.filter_map(|node| match node {
            Replica::Follower(f) => Some(f.log.as_slice()),
            Replica::Leader(_) => None,
        }))
        .collect();
    for id in &leader.acked {
        for (node, log) in logs.iter().enumerate() {
            if !log.iter().any(|w| w.id == *id) {
                return Err(format!("acknowledged write {id:?} missing on node {node}"));
            }
        }
    }
    Ok(())
}

impl fmt::Display for Put {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "put {} {}", self.key, self.value)
    }
}

impl FromStr for Put {
    type Err = &'static str;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let usage = "expected `put <key> <value>`, each 0 to 255";
        let words = text
            .strip_prefix("put ")
            .and_then(|put| put.split_once(' '));
        let (key, value) = words.ok_or(usage)?;
        Ok(Self {
            key: key.parse().map_err(|_| usage)?,
            value: value.parse().map_err(|_| usage)?,
        })
    }
}

/// Final state on one line. It shows payload changes, which the trace leaves out.
impl fmt::Display for Replica {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let log = match self {
            Self::Leader(leader) => {
                write!(f, "leader epoch={} acked=", leader.epoch)?;
                for id in &leader.acked {
                    write!(f, "{}.{},", id.epoch, id.index)?;
                }
                &leader.log
            }
            Self::Follower(follower) => {
                write!(f, "follower epoch={}", follower.log_epoch)?;
                &follower.log
            }
        };
        f.write_str(" log=")?;
        for Write { id, put } in log {
            write!(f, "{}.{}:{}={},", id.epoch, id.index, put.key, put.value)?;
        }
        Ok(())
    }
}
