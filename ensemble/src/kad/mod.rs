mod bucket;
mod distance;
mod lookup;
mod state;
mod table;
mod wire;

pub use bucket::KBucket;
pub use distance::XorDistance;
pub use lookup::KadFindOutcome;
pub use state::KadState;
pub use table::RoutingTable;
pub use wire::{
    ParsedFindNode, ParsedFindNodeResp, find_node_resp_tone, find_node_tone, mint_query_id,
    parse_find_node, parse_find_node_resp,
};

pub(crate) use lookup::{LookupShortlist, query_peer};

pub const KAD_K: usize = 20;

pub const KAD_ALPHA: usize = 3;

pub const KAD_MAX_ROUNDS: usize = 16;

pub const KAD_FIND_NODE_CHI: &str = "kad-find-node";

pub const KAD_FIND_NODE_RESP_CHI: &str = "kad-find-node-resp";
