# Headset Desk

**Controlador não oficial para Havit Fuxi H3.**

Painel nativo em Rust para controlar o modelo compatível **Havit Fuxi H3** pelo dongle USB
`040b:0897` no Linux. Oferece volume, mudo e microfone, além da correção para o
problema de áudio que afeta os canais estéreo ao reduzir o volume de hardware.

![Interface do aplicativo](assets/screenshots/overview.png)

Projeto independente e não oficial. As referências ao fabricante e ao modelo indicam apenas compatibilidade. O suporte de áudio deste aplicativo
é voltado ao **dongle USB de 2,4 GHz**; não gerencia saídas Bluetooth ou analógicas.

## Recursos

- Interface monocromática, ilustração genérica própria de headset e janela fixa de 1128 × 836.
- Volume e mudo independentes para saída e microfone do dispositivo compatível.
- Mixer PCM de reprodução mantido em 100%, com volume real por software no PipeWire.
- Monitoramento por eventos ALSA/PipeWire, sem consultas periódicas de áudio.
- Serviço opcional de usuário, que mantém a proteção com a janela fechada.
- Opção experimental de fluxo silencioso para tentar evitar o desligamento automático.
- Bateria somente quando o Linux recebe uma medição real do dispositivo.
- Diagnóstico em uma janela separada e comandos de terminal.
- Seção **Sobre** (botão ou tecla F1) com identificação de compatibilidade e aviso legal.

## Requisitos

- Linux com sessão gráfica X11 ou Wayland e OpenGL.
- Rust estável e Cargo; o projeto foi compilado com Rust 1.95.0.
- ALSA, PipeWire, PipeWire-Pulse e WirePlumber 0.4 ou posterior.
- systemd de usuário para ativação da correção e serviço opcional.
- Python 3 apenas para o instalador do atalho; não é necessário para executar o app.
- BlueZ/UPower são fontes opcionais para a leitura da bateria.

Dependências de compilação em Ubuntu/Pop!_OS e derivados:

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libasound2-dev libpulse-dev \
  libudev-dev libxkbcommon-dev libwayland-dev libx11-dev libxrandr-dev \
  libxi-dev libxcursor-dev libgl1-mesa-dev
```

## Compilar e executar

Na pasta do projeto:

```sh
cargo build --release --locked
./target/release/headset-desk
```

Ilustração, fonte e ícone são incorporados ao executável. O binário usa as bibliotecas
nativas de áudio e da sessão gráfica do Linux; ele não é um pacote estático universal.

Para desenvolvimento:

```sh
cargo run --locked
```

## Instalar ícone e atalho

```sh
python3 scripts/install.py
```

O instalador compila a versão release e instala, **sem sudo**:

| Arquivo | Local padrão |
| --- | --- |
| Executável | `~/.local/lib/headset-desk/headset-desk` |
| Atalho | `~/.local/share/applications/headset-desk.desktop` |
| Ícones | `~/.local/share/icons/hicolor/` |

Procure **Headset Desk** no menu de aplicativos. O instalador respeita
`XDG_DATA_HOME` e não altera o serviço de login. Para usar uma build já pronta:

```sh
python3 scripts/install.py --skip-build
```

O atalho versionado é genérico; o instalador grava nele o caminho da instalação
local. `--prefix /caminho` permite instalar em outro prefixo ou testar em uma pasta
separada. Esse prefixo alternativo não muda o local do serviço de usuário.

## Corrigir o áudio estéreo

Conecte o dongle e clique em **Ativar correção**. A ação salva uma regra de mixer
por software, reinicia o WirePlumber e pode interromper o áudio por alguns segundos.
O volume e o estado de mudo anteriores são preservados durante a ativação.

A aplicação valida a identidade USB e a placa ALSA antes de atuar. Usa a crate
`alsa` para manter os controles PCM de reprodução no máximo e uma conexão nativa
persistente com PipeWire-Pulse para volume e mudo. O microfone é ajustado apenas
quando há uma única entrada compatível na mesma placa; não altera a entrada padrão
do sistema nem controla microfones de outros dispositivos.

### Serviço opcional no login

```sh
./target/release/headset-desk install-service
systemctl --user status headset-desk.service
```

O serviço copia o executável para `~/.local/lib/headset-desk/` e é registrado em
`~/.config/systemd/user/headset-desk.service`. A proteção continua com a janela
fechada e inicia no próximo login. Após atualizar o código, compile novamente e
repita a instalação do serviço para atualizar sua cópia do executável.

Sem serviço, o monitor funciona durante o uso da janela. A regra de mixer por
software permanece salva em ambos os casos.

Para remover o serviço, preservando a regra de áudio:

```sh
./target/release/headset-desk remove-service
```

## Manter acordado: experimental

**Manter acordado** fica desligado por padrão. Quando ativado, envia PCM digital
zero, estéreo, a 48 kHz exclusivamente ao dispositivo compatível. Não gera tons e não modifica
volume ou mudo. Com o serviço instalado, funciona em segundo plano; sem ele,
funciona enquanto a janela estiver aberta.

A preferência é salva em `~/.config/headset-desk/keep-awake`. Um bloqueio de arquivo
impede fluxos duplicados. **Não altera o temporizador do firmware:** o headset pode
ignorar silêncio digital. A criação/remoção do fluxo foi testada, mas sua eficácia
para evitar o desligamento após 10–15 minutos ainda precisa de validação no hardware.
Manter o fluxo ativo pode aumentar o consumo de bateria e energia.

## Bateria e limitações

A porcentagem aparece somente quando há uma medição do modelo compatível no sysfs, BlueZ
(`Battery1.Percentage`, com Bluetooth conectado) ou UPower. Se o dongle não fornecer
o dado, o painel mostra **Não informada**. O app não estima a carga e não usa a
bateria do notebook. A leitura atualiza a cada minuto e ao clicar em **Atualizar**.
O suporte à leitura Bluetooth de bateria não implica controle de áudio Bluetooth.

Equalização, RGB, alteração do firmware e ativação remota do headset não estão
implementados. Quando o dongle está desconectado, os controles de áudio ficam
indisponíveis. Os controles do microfone têm testes automatizados de seleção;
a validação mais recente no dispositivo real ficou pendente por falta do dongle.

## Diagnóstico

```sh
./target/release/headset-desk diagnose
./target/release/headset-desk audio-status
./target/release/headset-desk battery-status
journalctl --user -u headset-desk.service --no-pager
```

## Migrar a instalação anterior

Instalações anteriores usavam o identificador técnico `havit-fuxi-h3`. Ele é mantido
somente em rotas de compatibilidade e não é a identidade atual do aplicativo.

1. Compile o novo executável e instale o novo atalho com `python3 scripts/install.py`.
2. Para usar o serviço, execute `./target/release/headset-desk install-service`.
   Essa ação explícita desativa o serviço legado reconhecido e ativa
   `headset-desk.service`, preservando o arquivo da unidade antiga. Serviços legados
   sem o marcador esperado são preservados e exigem revisão manual.
3. A preferência de manter acordado é lida da pasta antiga quando não existe uma
   preferência nova. Escritas usam `~/.config/headset-desk/`. O bloqueio do fluxo
   silencioso continua na pasta legada para evitar duplicação entre versões.
4. Regras WirePlumber antigas reconhecidas são reutilizadas sem alteração. Regras
   antigas personalizadas são preservadas e não são sobrescritas automaticamente.
   Instalações novas usam `99-headset-desk.lua` ou `99-headset-desk.conf`.

A alteração do código não renomeia instalações locais automaticamente. O instalador
remove o atalho antigo somente se identificar o formato exato criado pelo projeto.
Os executáveis antigos não são apagados automaticamente.

## Configurações e reversão

Os caminhos de configuração respeitam `XDG_CONFIG_HOME` (padrão `~/.config`).
A regra criada depende da versão do WirePlumber:

- 0.4: `wireplumber/main.lua.d/99-headset-desk.lua`.
- 0.5+: `wireplumber/wireplumber.conf.d/99-headset-desk.conf`.

Arquivos existentes com conteúdo diferente são preservados. Ao migrar de
WirePlumber 0.4 para 0.5+, ative a correção novamente para criar o novo formato.

Para reverter o áudio: remova o serviço, feche o aplicativo, remova apenas a regra
criada por ele e execute `systemctl --user restart wireplumber`. O comportamento
original do mixer e o problema de canais podem voltar.

Para remover o atalho e o executável padrão após desativar o serviço:

```sh
rm -f ~/.local/share/applications/headset-desk.desktop
rm -f ~/.local/lib/headset-desk/headset-desk
```

Se usou `XDG_DATA_HOME` ou prefixo personalizado, adapte os caminhos. Os ícones
ficam nas subpastas de `icons/hicolor` sob o nome `headset-desk`.

## Testes e contribuições

```sh
cargo fmt --all -- --check
cargo test --locked
cargo build --release --locked
```

Os testes padrão não acessam hardware nem modificam o áudio. Os testes reais são
opt-in e devem ser executados **um por vez**, com o dongle conectado:

```sh
HEADSET_DESK_LIVE_AUDIO_TEST=1 cargo test live_audio_correction -- --ignored --nocapture
HEADSET_DESK_LIVE_AUDIO_TEST=1 cargo test live_microphone_controls -- --ignored --nocapture
HEADSET_DESK_LIVE_AUDIO_TEST=1 cargo test live_silent_keep_awake -- --ignored --nocapture
HEADSET_DESK_LIVE_AUDIO_TEST=1 cargo test live_keep_awake_with_service -- --ignored --nocapture
```

Esses testes podem modificar volume/mudo temporariamente ou reiniciar o serviço.
Veja [CONTRIBUTING.md](CONTRIBUTING.md). O GitHub Actions verifica formatação, testes
sem hardware, build release e instalação em um prefixo temporário.

## Publicar no GitHub

Os passos para criar o remoto e enviar a branch estão em [docs/GITHUB.md](docs/GITHUB.md).

## Aviso legal

> Este é um projeto independente e não oficial. As denominações 'Havit' e 'Fuxi H3' pertencem aos seus respectivos titulares e são mencionadas apenas para indicar compatibilidade.

O projeto não é afiliado, patrocinado, aprovado ou mantido pelo fabricante.
As referências ao dispositivo não identificam a origem do aplicativo.
Este aviso não concede licença para fotografias ou marcas de terceiros.

O ícone e a ilustração genérica foram criados para o projeto e são distribuídos sob
MIT. A fotografia anterior, que continha inscrições e grafismo de terceiros, foi
removida do código-fonte distribuível e da nova build. A captura da interface foi
atualizada e não reproduz essa fotografia.

Foi realizada uma [pesquisa pública preliminar no INPI](docs/INPI_SEARCH.md): a busca
exata por Headset Desk não retornou resultados; o radical Headset retornou oito
processos, incluindo marcas em vigor. Isso não equivale à aprovação ou ao registro
do nome e não certifica ausência de conflitos. Não foi protocolado pedido de registro.
O inventário atualizado está em [docs/IDENTITY_AUDIT.md](docs/IDENTITY_AUDIT.md).

## Licença e referências

Código sob a [licença MIT](LICENSE). Fonte e dependências têm
atribuições em [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) e
[assets/README.md](assets/README.md).

- [WirePlumber: mixer ALSA](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration/alsa.html).
- [Migração de configuração 0.4/0.5](https://pipewire.pages.freedesktop.org/wireplumber/daemon/configuration/migration.html).
- [havitsolution: referência comunitária para a correção](https://github.com/hFerbic/havitsolution).
