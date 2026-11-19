# Identidade e recursos — revisão concluída no projeto

Revisão técnica em 18 de novembro de 2026. A pendência da fotografia foi resolvida
por substituição. Também foi realizada uma pesquisa pública preliminar do nome.
As conclusões técnicas abaixo não são uma certificação jurídica.

## Identidade

As opções apresentadas foram Headset Desk, Canal Duplo e AudioPanel H3.
O responsável pelo projeto escolheu **Headset Desk** antes das alterações.

- Nome público: Headset Desk.
- Pacote, executável, atalho, ícone e identificadores atuais: `headset-desk`.
- Título: Headset Desk — Controlador não oficial para Havit Fuxi H3.
- Fabricante e modelo aparecem somente em descrições de compatibilidade, dados
  retornados pelo hardware e rotas de compatibilidade com instalações anteriores.
- “Sobre” (botão ou F1) e README informam independência e ausência de afiliação.
- O projeto não afirma que seu nome foi registrado nem usa símbolo ®.

O projeto é Rust/eframe; não existem `package.json` ou `wails.json`.

## Inventário atual

| Recurso | Origem/licença | Resultado |
| --- | --- | --- |
| `assets/headset-illustration.svg` e `.png` | Desenho vetorial genérico original; MIT | Substitui a fotografia, sem inscrições, símbolos ou logotipos de fabricantes |
| `assets/icons/headset-desk.svg` e PNGs | Ícone genérico original; MIT | Mantido, sem logotipo oficial |
| `assets/screenshots/overview.png` | Captura da interface atual com ilustração própria | Não reproduz a fotografia anterior |
| `assets/RussoOne-Regular.ttf` | Google Fonts / SIL OFL | Licença e atribuição preservadas |
| Foto anterior (`assets/fuxi-h3-cutout.png`) | Origem/licença original não documentadas | Retirada da árvore distribuível e da nova build |

Não há arquivo de logotipo oficial de fabricante usado como identidade do app.
A ilustração não é uma representação oficial nem uma reprodução fiel do modelo.
Ela foi criada com primitivas vetoriais próprias, não por traçado/edição da fotografia.

A retirada da foto e a regeneração da captura resolvem a necessidade de obter uma
licença dessa fotografia para estes recursos atuais. Não regularizam fotografias,
capturas ou executáveis antigos que ainda a contenham. Use a nova build `headset-desk`
para distribuição. O repositório estava sem commits; a imagem retirada não faz parte
do conteúdo preparado para o primeiro commit.

## Aviso e linguagem

> Este é um projeto independente e não oficial. As denominações 'Havit' e 'Fuxi H3' pertencem aos seus respectivos titulares e são mencionadas apenas para indicar compatibilidade.

A redação foi ajustada para não afirmar uma situação de registro de marca que não
foi verificada. Também se informa a ausência de afiliação, patrocínio, aprovação ou
manutenção pelo fabricante. O nome comercial não é usado como assinatura do app.

## Pesquisa do nome

A consulta pública do INPI foi realizada e registrada em [INPI_SEARCH.md](INPI_SEARCH.md).
A busca exata por Headset Desk não retornou resultados. A busca pelo radical
Headset retornou oito processos, incluindo dois registros em vigor de outros sinais.

Isso não certifica inexistência de conflito, disponibilidade ou registrabilidade.
Não foi realizado exame jurídico profissional nem protocolado pedido de registro.
A revisão não transforma “nenhum resultado exato” em uma autorização de uso.

## Compatibilidade e migração

IDs USB `040b:0897` e nomes de dispositivo necessários a BlueZ/sysfs permanecem
inalterados. O identificador anterior aparece apenas em migração de preferências,
serviço, atalho, regras de áudio, bloqueio de fluxo e alias de teste.

O código não altera instalações locais automaticamente. A instalação explícita do
serviço novo desativa somente uma unidade legada reconhecida. Preferências antigas
são lidas como fallback; regras intactas são reutilizadas e conteúdo personalizado
é preservado. Os testes dessas rotas são executáveis sem hardware.

## Fontes e limite jurídico

- [Lei 9.279/1996, arts. 129–132](https://www.gov.br/mdic/pt-br/acesso-a-informacao/institucional/atos-normativos/leis/lei-no-9-279-de-14-de-maio-de-1996):
  proteção das marcas e limitações sujeitas a condições; não se afirma enquadramento
  automático do aplicativo em uma exceção.
- [Lei 9.610/1998, arts. 7º, VII, 29 e 79](https://www2.camara.leg.br/legin/fed/lei/1998/lei-9610-19-fevereiro-1998-365399-normaatualizada-pl.html):
  fotografias e utilização de obras; a origem de um recurso não é regularizada pelo
  aviso de independência ou pela licença MIT do código.
- [INPI: guia básico](https://www.gov.br/inpi/pt-br/servicos/marcas/guia-basico/guia-basico):
  busca e registro de marcas. Evidências e escopo da consulta estão no relatório próprio.

Concluídas: substituição do recurso com origem pendente, identidade independente,
avisos, atribuição da fonte e pesquisa preliminar documentada. Uma garantia de
conformidade jurídica ou liberação formal do nome não é um resultado que esta
revisão técnica possa emitir.
