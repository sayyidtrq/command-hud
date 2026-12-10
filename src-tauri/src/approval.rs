use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::oneshot;
use uuid::Uuid;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ApprovalRequest {
    pub id: String,
    pub source: String,
    pub title: String,
    pub detail: String,
    pub risk: String,
    pub ttl_secs: u64,
    pub expires_at_ms: i64,
}

pub struct ApprovalBroker {
    pending: Mutex<HashMap<String, oneshot::Sender<bool>>>,
}

impl ApprovalBroker {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
        }
    }

    pub fn register(
        &self,
        source: &str,
        title: String,
        detail: String,
        risk: &str,
        ttl_secs: u64,
    ) -> (ApprovalRequest, oneshot::Receiver<bool>) {
        let id = Uuid::new_v4().to_string();
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        let req = ApprovalRequest {
            id: id.clone(),
            source: source.to_string(),
            title,
            detail,
            risk: risk.to_string(),
            ttl_secs,
            expires_at_ms: now_ms + (ttl_secs as i64) * 1000,
        };

        let (tx, rx) = oneshot::channel();
        let mut map = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        map.insert(id, tx);

        (req, rx)
    }

    pub fn resolve(&self, id: &str, approved: bool) -> bool {
        let tx = {
            let mut map = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            map.remove(id)
        };
        if let Some(sender) = tx {
            let _ = sender.send(approved);
            true
        } else {
            false
        }
    }

    pub async fn await_decision(&self, id: &str, rx: oneshot::Receiver<bool>, ttl_secs: u64) -> bool {
        let result = tokio::time::timeout(Duration::from_secs(ttl_secs), rx).await;
        // Clean up entry in case of timeout
        {
            let mut map = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            map.remove(id);
        }
        matches!(result, Ok(Ok(true)))
    }
}

#[cfg(test)]
mod tests {
    use super::ApprovalBroker;

    #[tokio::test]
    async fn approves_and_denies_cleanly() {
        let broker = ApprovalBroker::new();
        let (req, rx) = broker.register("mcp", "Kill :8080".into(), "node.exe".into(), "high", 5);
        assert!(broker.resolve(&req.id, true));
        assert!(broker.await_decision(&req.id, rx, 5).await);

        let (req2, rx2) = broker.register("mcp", "Kill :3000".into(), "vite".into(), "high", 5);
        assert!(broker.resolve(&req2.id, false));
        assert!(!broker.await_decision(&req2.id, rx2, 5).await);
    }

    #[tokio::test]
    async fn timeout_fails_closed() {
        let broker = ApprovalBroker::new();
        let (req, rx) = broker.register("mcp", "Timeout test".into(), "detail".into(), "high", 1);
        assert!(!broker.await_decision(&req.id, rx, 1).await);
        // Subsequent late resolve should return false
        assert!(!broker.resolve(&req.id, true));
    }
}
