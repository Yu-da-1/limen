pub mod list_files;
pub mod read_file;
pub mod write_file;

use anyhow::Result;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

use self::list_files::ListFilesTool;
use self::read_file::ReadFileTool;
use self::write_file::WriteFileTool;

pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    fn parameters_schema(&self) -> Value;
    fn execute(&self, params: Value) -> Result<String>;
}

pub struct ToolRegistry {
    tools: HashMap<String, Box<dyn Tool>>,
}

impl ToolRegistry {
    pub fn with_default_tools(allowed_root: PathBuf) -> Self {
        let mut tools: HashMap<String, Box<dyn Tool>> = HashMap::new();
        let read = ReadFileTool::new(allowed_root.clone());
        let write = WriteFileTool::new(allowed_root.clone());
        let list = ListFilesTool::new(allowed_root);
        tools.insert(read.name().to_string(), Box::new(read));
        tools.insert(write.name().to_string(), Box::new(write));
        tools.insert(list.name().to_string(), Box::new(list));
        Self { tools }
    }

    pub fn execute(&self, name: &str, params: Value) -> Result<String> {
        let tool = self
            .tools
            .get(name)
            .ok_or_else(|| anyhow::anyhow!("unknown tool: {name}"))?;
        tool.execute(params)
    }

    pub fn tool_specs(&self) -> Vec<Value> {
        let mut specs = Vec::with_capacity(self.tools.len());
        for tool in self.tools.values() {
            specs.push(serde_json::json!({
                "name": tool.name(),
                "description": tool.description(),
                "parameters": tool.parameters_schema()
            }));
        }
        specs
    }
}
