use async_trait::async_trait;
use crate::error::ForgeError;
use crate::message::{AgentRole, Envelope};
use std::sync::Arc;

pub struct AgentContext {
    pub config: Arc<crate::config::ForgeConfig>,
}

#[async_trait]
pub trait Agent: Send + Sync + 'static {
    fn role(&self) -> AgentRole;
    async fn handle(&mut self, msg: Envelope) -> Result<Vec<Envelope>, ForgeError>;
    async fn init(&mut self, ctx: AgentContext) -> Result<(), ForgeError>;
    async fn shutdown(&mut self) -> Result<(), ForgeError>;
}
