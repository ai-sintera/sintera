use sintera_api::native_tool_definitions;

#[test]
fn native_definitions_pass_model_preflight_without_mcp_or_provider_configuration() {
    let definitions = native_tool_definitions().unwrap();
    assert_eq!(definitions.len(), 8);
    assert!(definitions.iter().all(|definition| {
        definition.contract_version == "1.0"
            && definition.name != "shell"
            && definition.input_schema.is_object()
    }));
}
