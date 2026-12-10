use tokenizer::token::internal_type::InternalType;
use utils::{collections::shared_str::SharedStr, impl_sol_ids};

impl_sol_ids!(TypeNodeId);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TypeNode {
    Custom(SharedStr),
    Internal(InternalType),
}
