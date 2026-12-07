# Catraca

Venda de ingressos para eventos pequenos (shows em bar, workshops, meetups). Este repositório contém o MVP construído em modo agente a partir do brief da fundadora ([project-intent.txt](project-intent.txt)): um PRD que liga as features, spec, plano e contrato por feature, e relatórios de avaliação feitos por um agente separado de quem implementou.

> **Status:** em construção. A F01 (Foundation and Harness) entrega o ambiente: os três comandos abaixo, o banco com migrations e seed, o health check e a casca do frontend. A F02 (Accounts and Access) entrega cadastro, login, logout, sessões e o controle de acesso à área do organizador e a "Meus ingressos". A F03 (Event Management) entrega a área do organizador: "Meus eventos", criação, edição, publicação e cancelamento de eventos. A F04 (Ticketing Core) entrega o ingresso, a regra de lotação e o gateway de pagamento simulado. A F05 (Storefront and My Tickets) entrega a vitrine pública, a página de cada evento com a compra do participante e "Meus ingressos". As demais features entram wave a wave. O andamento de cada feature está em [docs/prd_progress.json](docs/prd_progress.json).

## Como rodar

**Pré-requisitos:** Linux ou macOS (no Windows, use o WSL) com **Docker** (Compose v2), **Git** e **Node.js LTS**. Qualquer outro runtime (Rust, Postgres, nginx) roda em container. Não precisa de `npm install`, `.env` nem chave de pagamento.

**Configuração padrão sem segredos:** o modo padrão usa o **gateway de pagamento simulado** (o único modo embutido) e não precisa de chave de pagamento, de chave de gateway nem de arquivo `.env`. Toda variável usada pelo `compose.yaml` tem valor padrão ou é definida ali mesmo.

| Ação | Comando | O que faz |
|---|---|---|
| Subir | `./scripts/up.sh` | Constrói as imagens, sobe banco, API e web, aplica as migrations, carrega a seed e espera tudo ficar saudável |
| Derrubar | `./scripts/down.sh` | Remove todos os containers e a rede que a subida criou. Os dados do banco ficam guardados; para apagá-los também, use `./scripts/down.sh --volumes` |
| Gates | `./scripts/gates.sh` | Roda, em container: shellcheck, rustfmt, clippy, checagem de arquitetura, testes do backend (com um Postgres descartável), lint, typecheck e testes do frontend |

A primeira subida, com o cache do Docker vazio, leva até ~10 minutos por causa do build do Rust. As seguintes levam menos de 2 minutos. Ao final, o terminal mostra `Catraca is up` com os endereços.

Outros comandos úteis:
- Rodar a seed de novo com o ambiente no ar (é idempotente, não duplica nada): `docker compose exec api catraca-api seed`
- Ver os logs: `docker compose logs -f api`
- Se a subida falhar (Docker parado, porta ocupada, health check que não fica verde, erro na seed), o comando termina com código diferente de zero, explica a causa e não deixa containers pela metade.

## Endereços

| Variável | Endereço | O que é |
|---|---|---|
| `$WEB` | http://localhost:3000 | Produto: vitrine, "Meus ingressos" e área do organizador |
| `$API` | http://localhost:3000 | API de parceiros, em `/api/partner/*` |

A porta pode ser trocada com `CATRACA_PORT=8080 ./scripts/up.sh`. O banco não fica exposto no host. Para inspecioná-lo, use `docker compose exec db psql -U catraca -d catraca`.

## Credenciais

Contas criadas pela seed, carregada em toda subida sem duplicar. Rodar a seed de novo devolve nome, papel e senha destas contas aos valores abaixo. A senha é a mesma para as três.

| Papel | E-mail | Senha |
|---|---|---|
| Organizador A | `organizador.a@catraca.dev` | `catraca123` |
| Organizador B | `organizador.b@catraca.dev` | `catraca123` |
| Participante | `participante@catraca.dev` | `catraca123` |

Qualquer pessoa pode se cadastrar em http://localhost:3000/signup, e todo cadastro cria um **participante**. Não existe rota nem formulário que crie organizador: os organizadores são só os da seed.

A sessão fica num cookie `HttpOnly` (`catraca_session`) e expira depois de 7 dias sem uso. Para testar a expiração sem editar arquivos, suba com uma duração menor: `CATRACA_SESSION_TTL_SECONDS=10 ./scripts/up.sh`.

**Chave de parceiro (`X-Api-Key`):** a ser definida e documentada aqui pela F06 (Partner API).

## Mapa dos artefatos

| Artefato | Onde está |
|---|---|
| Brief original | [project-intent.txt](project-intent.txt) |
| PRD (features, dependências, waves, critérios de aceite, fora de escopo) | [docs/prd.md](docs/prd.md) |
| Arquivo de estado do projeto | [docs/prd_progress.json](docs/prd_progress.json) |
| Porta de entrada dos agentes (comandos, regras R01–R13, convenções) | [AGENTS.md](AGENTS.md); o [CLAUDE.md](CLAUDE.md) aponta para ele |
| Ambiente (Compose, Dockerfiles, nginx, scripts) | [compose.yaml](compose.yaml), [docker/](docker/), [scripts/](scripts/) |
| Backend (Rust) e frontend (React) | [backend/](backend/), [frontend/](frontend/) |

Cada feature tem uma pasta com `spec.md`, `plan.md`, `contract.md` e os relatórios de avaliação (`eval-report-<timestamp>.md`):

| Feature | Wave | Pasta |
|---|---|---|
| F01 Foundation and Harness | 1 | [docs/F01-foundation-and-harness/](docs/F01-foundation-and-harness/) |
| F02 Accounts and Access | 2 | [docs/F02-accounts-and-access/](docs/F02-accounts-and-access/) |
| F03 Event Management | 3 | [docs/F03-event-management/](docs/F03-event-management/) |
| F04 Ticketing Core | 4 | [docs/F04-ticketing-core/](docs/F04-ticketing-core/) |
| F05 Storefront and My Tickets | 5 | [docs/F05-storefront-and-my-tickets/](docs/F05-storefront-and-my-tickets/) |
| F06 Partner API | 5 | `docs/F06-partner-api/` (a gerar) |
| F07 Check-in | 5 | `docs/F07-check-in/` (a gerar) |
| F08 Event Dashboard | 5 | `docs/F08-event-dashboard/` (a gerar) |

**PRs da wave paralela (wave 5: F05, F06, F07, F08):** *pendente — os links entram aqui depois do merge.*

## Decisões

**Stack.**
- **Backend:** Rust (axum, sqlx), em Clean Architecture com uma crate por camada (`domain` ← `usecase` ← `infra` ← `app`). É o próprio Cargo que impede uma camada de importar a de fora, e os gates checam a arquitetura automaticamente. Com os limites garantidos pelo compilador e não pela disciplina de cada agente, várias features podem ser implementadas em paralelo sem se misturar.
- **Banco:** PostgreSQL 16, que oferece transações e travas de linha, a base da garantia de lotação.
- **Frontend:** React (Vite) servido por nginx, que também faz o proxy de `/api` para o backend. Tudo fica na mesma origem, então os cookies de sessão funcionam sem configurar CORS.
- **Containers:** tudo roda em Docker, porque a máquina do avaliador só tem Docker, Git e Node. Só a porta do nginx (3000) é publicada no host; banco e API ficam na rede interna do Compose.
- **Migrations e seed:** migrations SQL versionadas, só para frente, embutidas no binário e aplicadas a cada subida. A seed é um conjunto de arquivos SQL idempotentes (`backend/seeds/`), executados em ordem a cada subida, cada um na sua transação e registrado na tabela `seed_history`.
- **Gates:** rodam dentro de um container com Rust, Node e shellcheck, contra a árvore de trabalho e um Postgres descartável, e listam todas as etapas que falharam.

**Lotação sob concorrência (R07).** A compra abre uma transação, lê o evento com `SELECT … FOR UPDATE`, conta as vagas ocupadas (ingressos `pending` e `confirmed`) e insere o novo ingresso, tudo antes do `commit`. Como a trava é a linha do evento, as compras de um mesmo evento entram uma de cada vez no banco, qualquer que seja o número de processos da aplicação, e a contagem que cada uma vê já inclui as anteriores. A mudança de lotação, a publicação e o cancelamento usam a mesma trava, então uma redução de lotação nunca deixa ingressos sem vaga. A prova são testes automatizados que rodam nos gates contra um Postgres de verdade: 30 compras simultâneas para 5 vagas (exatamente 5 vendidas, 25 `sold_out`), repetidas em vários eventos novos, e uma edição de lotação concorrente com compras. Tirando a trava do código, os dois testes falham.

**Resposta assíncrona do gateway.** A compra responde na hora com `pending` e, na mesma transação, grava uma tentativa de pagamento com a decisão do simulador e o horário em que ela deve chegar (2–5 s ou 30–40 s, conforme o final do cartão). Um worker dentro da API roda a cada 500 ms, reserva as tentativas vencidas com `FOR UPDATE SKIP LOCKED` e aplica cada resposta numa transação própria. A transição só acontece se o ingresso ainda estiver `pending` (a linha do ingresso é lida com trava, a mesma que o cancelamento usa ao acertá-lo), então uma resposta que chega depois do cancelamento não muda nada e fica registrada como ignorada. As tentativas ficam no banco e sobrevivem a um restart; o cancelamento do evento acerta todos os ingressos ativos na própria transação, bem dentro dos 10 s da R11.

**Contas, sessões e acesso.** As senhas são guardadas só como hash argon2id. A sessão fica no servidor: o cookie leva um token aleatório, o banco guarda apenas o SHA-256 dele, e "Sair" apaga a sessão. O acesso é checado em três camadas: o nginx consulta o backend antes de servir uma página de `/organizer/**` ou `/my-tickets` (visitante vai para o login; o papel errado recebe `403`), o React protege a navegação dentro do app, e cada rota da API confere a sessão de novo.

**Eventos do organizador.**
- **Uma trava por evento nas mudanças:** editar, publicar e cancelar leem o evento com `SELECT … FOR UPDATE` e salvam na mesma transação, aberta pelo caso de uso. Duas ações simultâneas no mesmo evento (um clique duplo, publicar e cancelar ao mesmo tempo) entram uma de cada vez, e a segunda já vê o estado novo. A compra de ingressos usa a mesma trava.
- **404 de verdade no evento de outro organizador:** antes de servir `/organizer/events/{id}`, o nginx pergunta à API se a conta logada é a dona. Se não for (ou se o evento não existir), a página responde `404`, com o mesmo documento do SPA e nenhum dado do evento, e o `curl` vê o mesmo status que o navegador.

**Vitrine e compra (F05).**
- **404 de verdade em `/events/{id}`:** antes de servir a página pública de um evento, o nginx pergunta à API (`GET /api/storefront/events/{id}`). Evento à venda responde `200` com o SPA; rascunho, cancelado, inexistente ou id malformado responde `404`, com o mesmo documento do SPA (que mostra "Evento não disponível") e nenhum dado do evento. Qualquer outro caminho abaixo de `/events/` também é `404`. O `curl` e o navegador veem o mesmo status.
- **Número do cartão:** a página remove os espaços e exige 16 dígitos antes de enviar ("O número do cartão precisa ter 16 dígitos"); a API continua estrita e recusa qualquer coisa que não sejam exatamente 16 dígitos. A normalização é uma conveniência do formulário, não uma segunda regra da API.
- **Leituras da vitrine em uma feature própria:** a lista, o detalhe e "Meus ingressos" ficam num porto de leitura próprio (`StorefrontQueries`), sem tocar nas consultas de eventos e de ingressos, para que as features da mesma wave não conflitem. As listas não têm paginação.

**Avaliação isolada do implementador.** Cada feature é implementada por um agente e avaliada contra o seu `contract.md` por outro agente, com contexto vazio: um subagente novo (`ironclad:evaluator`) ou outra sessão. Cada avaliação gera um `eval-report-<timestamp>.md` novo, com data, commit avaliado, ferramenta e modelo, e o veredito de cada item com evidência. Um relatório nunca é alterado depois de commitado: um item reprovado volta para correção e gera um relatório novo.

## Regras de entrega

- Um projeto por repositório. Tudo o que é entregue fica na branch `main`.
- As features são implementadas na ordem das waves do PRD, cada uma na sua branch e integrada à `main` por PR.
- A wave paralela (wave 5) roda em branches e worktrees separadas, ao mesmo tempo. Os PRs continuam visíveis no GitHub depois do merge, mesmo que as branches sejam apagadas.
- Quem implementa não avalia. O relatório mais recente de cada feature precisa aprovar todos os itens do contrato, e o arquivo de estado precisa bater com a realidade na entrega.
