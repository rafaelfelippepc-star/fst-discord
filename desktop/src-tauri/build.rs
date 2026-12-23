fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "get_config",
                "save_config",
                "connect",
                "set_global_shortcuts",
                "set_game_presence",
                "set_voice_state",
                "verificar_atualizacao_agora",
                "avisar_bandeja",
                "suspender_atalhos_globais",
            ]),
        ),
    )
    .unwrap();
}
