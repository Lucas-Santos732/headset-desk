# Política de Segurança

## Versões suportadas

As correções de segurança são aplicadas na branch `main` para a versão atual do projeto.

| Versão | Suportada |
| --- | --- |
| 0.1.x (`main`) | Sim |

## Como relatar uma vulnerabilidade

Não abra uma issue pública para vulnerabilidades exploráveis. Utilize o recurso
**Report a vulnerability** (GitHub Private Vulnerability Reporting) na aba
**Security** do repositório, incluindo:

1. Descrição clara do problema e do impacto potencial.
2. Passos mínimos para reprodução (ambiente Linux, variáveis ou caminhos envolvidos).
3. Sugestão de mitigação, se disponível.

## Escopo de segurança do aplicativo

- O aplicativo atua sem privilégios de superusuário (`root`/`sudo`), operando apenas
  no espaço do usuário atual (`XDG_CONFIG_HOME`, `XDG_DATA_HOME` e `~/.local`).
- Ações de hardware e áudio exigem correspondência explícita ao identificador USB
  `040b:0897` e à respectiva placa ALSA/PipeWire.
- Escritas de configuração, serviço e instalação utilizam criação exclusiva (`O_EXCL`),
  permissões restritas e recusa de links simbólicos nos arquivos gerenciados.
