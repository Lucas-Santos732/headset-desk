# Enviar o projeto para o GitHub

O repositório local usa a branch `main`. O código-fonte, `Cargo.lock`, documentação,
fonte, imagens e ícones devem ser versionados. A pasta `target/` e executáveis não
entram no Git; builds podem ser distribuídas separadamente em uma release.

1. Crie um repositório vazio na sua conta do GitHub. Não gere outro README,
   `.gitignore` ou licença nessa etapa, pois estes arquivos já existem no projeto.
2. No terminal, abra a pasta deste projeto e confira o que será enviado:

   ```sh
   git status
   git diff --cached --stat
   ```

3. Faça o primeiro commit local:

   ```sh
   git add .
   git commit -m "Initial commit: Headset Desk unofficial headset controller"
   ```

4. Substitua `SEU_USUARIO` pela sua conta e, se necessário, ajuste o nome do repo:

   ```sh
   git remote add origin https://github.com/SEU_USUARIO/headset-desk.git
   git push -u origin main
   ```

O fluxo do GitHub Actions começa após o push. Os testes reais de áudio são
ignorados na CI porque exigem hardware e alteram o áudio da máquina.
Nenhum repositório remoto ou push é criado pelo preparo local.
