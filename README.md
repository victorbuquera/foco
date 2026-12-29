# Foco

App de foco para Windows: tarefas, timer e um registro automático de onde o tempo foi. Feito em Rust, com
interface em [Slint](https://slint.dev) e banco SQLite local.

![Janela do Foco, com as tarefas de hoje à esquerda e o painel à direita: foco do dia, linha do tempo, apps mais usados e constância](docs/prints/painel.png)

<table>
  <tr>
    <th>Hoje</th>
    <th>Registro</th>
    <th>Hábitos</th>
  </tr>
  <tr>
    <td><img src="docs/prints/hoje.png" alt="Tela Hoje, com um pomodoro em andamento, as tarefas do dia e o tempo previsto de cada uma"></td>
    <td><img src="docs/prints/registro.png" alt="Tela Registro, com a nota do dia, a linha do tempo e o tempo por app"></td>
    <td><img src="docs/prints/habitos.png" alt="Tela Hábitos, com os últimos sete dias de cada um"></td>
  </tr>
</table>

No modo foco, só o timer fica na tela, por cima das outras janelas. Nos Ajustes você escolhe entre a barrinha e a
pílula, que fica no alto da tela e se abre quando o mouse passa por ela:

<img src="docs/prints/modo-foco.png" width="472" alt="Barrinha com o tempo restante, a tarefa e os botões">

<img src="docs/prints/pilula.png" width="340" alt="Pílula com o tempo restante e a tarefa">

Os dados dos prints são fictícios.

## O que ele faz

- **Tarefas:** as de hoje separadas das que ficam para depois, subtarefas, projetos com cor, busca, tempo previsto
  ao lado do real e tarefas que se repetem por dia da semana ou do mês. Excluir pode ser desfeito.
- **Anotar de qualquer programa:** `Win` `Alt` `N` abre um campo por cima do que estiver na tela.
- **Timer:** pomodoro de 25 minutos, bloco com a duração que você escolher ou cronômetro. O descanso sugerido é
  de 5 minutos e, a cada quatro pomodoros, de 15. Quando o tempo acaba, um aviso sem som aparece por cima dos
  outros programas, com mais 5 minutos ou a próxima tarefa a um clique. Depois de 5 minutos sem mouse nem teclado,
  o timer pausa e desconta esse tempo.
- **Hábitos:** dias seguidos, recorde e como marcar um dia esquecido.
- **Rastreio automático:** registra o app ou site que está na frente e separa trabalho, distração e neutro. A nota
  do dia, de 0 a 100, é a parte de foco no tempo de foco e distração.
- **Painel:** ao lado das tarefas, o dia em faixas de dez minutos, os últimos 7 ou 30 dias, o melhor horário e a
  constância. Clicar numa tarefa dele abre o cartão dela na lista, e clicar num app abre o registro para mudar a
  categoria. O botão "Painel" recolhe esse lado, e o Foco lembra como você deixou.
- **Resumo no Obsidian:** quando o dia acaba, escreve os números dele no fim da nota do dia, na
  pasta que você escolher.
- **Bandeja:** continua rodando depois de fechar a janela, até você escolher "Sair" no ícone. Pode iniciar com o
  Windows.

## Privacidade

- Tudo fica no computador, em `%LOCALAPPDATA%\Foco\foco.db`.
- O rastreio lê só o nome do app, o título da janela e há quanto tempo o mouse e o teclado estão parados. Nunca
  lê o que é digitado nem o conteúdo da tela.
- Janelas anônimas não são registradas.
- O que estiver em "Nunca olhar" também não. Gerenciadores de senha e bancos já vêm nessa lista, e incluir um app
  nela apaga o que já havia dele.
- O rastreio pode ser pausado a qualquer momento. Com ele desligado, o Foco ainda confere há quanto tempo o mouse e o
  teclado estão parados, só para pausar o timer.

## Como rodar

Precisa do Windows e do Rust 1.95 ou mais novo.

```powershell
cargo run --release
```

A pasta que recebe o resumo diário se escolhe em Ajustes, "Pasta do diário". Até lá, vale a pasta `Diário` do
cofre definido em `COFRE_DO_OBSIDIAN`, em [src/main.rs](src/main.rs), ou na variável `FOCO_COFRE`. Para
experimentar sem tocar nos dados de verdade, abra outro terminal e troque também o `LOCALAPPDATA`:

```powershell
$env:LOCALAPPDATA = "$env:TEMP\foco-teste"
$env:FOCO_COFRE = "$env:TEMP\foco-teste\cofre"
New-Item -ItemType Directory -Force "$env:FOCO_COFRE\Diário"
cargo run
```

Os testes usam bancos em memória ou temporários:

```powershell
cargo test
```

## Atalhos

| Teclas | O que faz |
| --- | --- |
| `Win` `Alt` `N` | Anotar uma tarefa, em qualquer programa |
| `Ctrl` `N` | Nova tarefa |
| `Ctrl` `F` | Buscar |
| `Ctrl` `1`, `2` | Hoje e Registro |
| `Ctrl` `3` | Mostrar ou recolher o painel |
| `Ctrl` `Enter` | Focar na tarefa escolhida |
| `Ctrl` `D` | Deixar a tarefa escolhida para depois ou trazer para hoje |
| `Ctrl` `Z` | Desfazer a exclusão |
| `Ctrl` `P` | Pausar ou continuar |
| `Ctrl` `E` | Encerrar a sessão |
| `Ctrl` `M` | Entrar no modo foco ou sair |
| `F1` | Lista completa |

## Por dentro

Toda função é um comando de `Foco::executar`, em [src/comandos.rs](src/comandos.rs), e a interface só fala com o
banco por ele.

| Onde | O que tem |
| --- | --- |
| `src/` | Regras do app, banco, leitura da janela da frente e ligação com a interface |
| `ui/` | Telas em Slint |
| `tests/` | Testes dos comandos |
