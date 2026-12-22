# Como lançar uma versão (e a atualização automática)

O app se atualiza sozinho a partir do GitHub Releases: ele lê
`https://github.com/Rakjsu/DealScout/releases/latest/download/latest.json`, confere a assinatura
com a chave pública embutida no app e **só atualiza quando o usuário clica** em "Atualizar e reiniciar".

Enquanto o `pubkey` em `src-tauri/tauri.conf.json` for o texto `REPLACE_WITH_DEALSCOUT_UPDATER_PUBKEY`,
a atualização fica desligada (o app só registra uma linha no log; o card Atualizações avisa discretamente).

## 1. Gerar a chave (uma vez só)

No PowerShell:

```
npx tauri signer generate -w $env:USERPROFILE\.tauri\dealscout.key
```

Você escolhe a senha. Isso cria `dealscout.key` (privada) e `dealscout.key.pub` (pública).

- Guarde a chave privada e a senha **fora do repositório**, com backup (gerenciador de senhas + cópia offline).
- **Perder a chave impede atualizar quem já instalou**: o app só aceita atualizações assinadas pela chave
  cuja parte pública ele traz. Nesse caso só reinstalando a mão.
- Nunca faça commit da chave privada.

## 2. Colocar a chave pública no app

Abra `dealscout.key.pub`, copie o conteúdo inteiro (uma linha) e troque o texto
`REPLACE_WITH_DEALSCOUT_UPDATER_PUBKEY` em `plugins.updater.pubkey` de `src-tauri/tauri.conf.json`.
A chave pública pode ir para o repositório. Faça commit.

Só versões **construídas depois** disso trazem a chave; instalações anteriores continuam sem atualização automática.

## 3. Criar os 2 secrets no GitHub

Repositório > Settings > Secrets and variables > Actions > New repository secret:

| Nome | Valor |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | o conteúdo de `dealscout.key` |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | a senha escolhida |

## 4. Lançar uma versão

1. Suba a versão **nos 3 arquivos**: `package.json`, `src-tauri/Cargo.toml` e `src-tauri/tauri.conf.json`
   (o workflow falha logo no início se algum não bater com a tag).
2. Commit e push da branch.
3. Crie a tag e envie: `git tag vX.Y.Z` e `git push origin vX.Y.Z`.
4. O workflow `release` roda os testes, compila, **assina** e cria um release em **rascunho** com o
   instalador, o `.sig` e o `latest.json`.
5. Confira o rascunho (arquivos e texto) e **publique**. As "Novidades" mostradas no app vêm do
   `latest.json`, gerado no build a partir dos assuntos dos commits desde a tag anterior; editar o
   texto do rascunho depois **não** muda o que o app mostra (para mudar, corrija os commits e refaça a tag).
   O workflow também falha de propósito se a chave pública em `tauri.conf.json` ainda for o placeholder.

Desde o tauri-action v1, os endereços dentro do `latest.json` são `api.github.com/.../releases/assets/<id>`
(antes, `releases/download/<tag>/...`); o atualizador do app aceita os dois.

O `latest.json` só vale depois que o rascunho é publicado: `releases/latest` ignora rascunhos, então
ninguém recebe a atualização antes disso.

## Build local

`npx tauri build` funciona sem a chave privada: `createUpdaterArtifacts` fica só em
`src-tauri/tauri.conf.release.json`, usado apenas pelo workflow (`--config`). Para testar a geração
dos artefatos de atualização localmente, defina `TAURI_SIGNING_PRIVATE_KEY` (e a senha) e rode
`npx tauri build --config src-tauri/tauri.conf.release.json`.
