# Contribuir

Use uma versão estável do Rust e instale as dependências Linux descritas no README.

Antes de enviar uma alteração:

```sh
cargo fmt --all -- --check
cargo test --locked
cargo build --release --locked
```

Os testes padrão não alteram o áudio nem precisam do headset. Testes marcados como
`ignored` acessam hardware real, podem reiniciar o WirePlumber e alterar volume ou
mudo temporariamente. Execute apenas um teste de hardware por vez, usando o filtro
pelo nome e `HEADSET_DESK_LIVE_AUDIO_TEST=1`.

Ao relatar problemas, inclua a distribuição Linux, as versões de PipeWire e
WirePlumber, o modo de conexão e a saída de `audio-status` ou `diagnose`.
Para mudanças de interface, inclua uma captura apenas da janela do aplicativo.
Não adicione `target/`, executáveis, dumps ou configurações pessoais ao repositório.

As contribuições de código são recebidas sob a licença MIT do projeto.

Use Headset Desk como nome do aplicativo. Nomes de fabricantes/modelos aparecem
apenas em descrições de compatibilidade, dados de detecção e atribuições. Não
introduza logotipos oficiais como identidade do app. Documente a licença de novos
recursos em THIRD_PARTY_NOTICES.md.
