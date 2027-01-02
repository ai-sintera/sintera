use sintera_model_gateway::{ModelError, ToolDefinition, preflight_schema};
use sintera_tools::NativeToolRegistry;

/// Public native function definitions for iterative composition. Schema conformance is necessary
/// but never authorizes execution; every resulting call still enters the Tool Gateway policy boundary.
pub fn native_tool_definitions() -> Result<Vec<ToolDefinition>, ModelError> {
    NativeToolRegistry::new()?
        .schemas()
        .iter()
        .map(|schema| {
            preflight_schema(&schema.input_schema)?;
            Ok(ToolDefinition {
                name: schema.name.clone(),
                contract_version: schema.contract_version.clone(),
                input_schema: schema.input_schema.clone(),
            })
        })
        .collect()
}
