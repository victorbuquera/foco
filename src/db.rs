use std::path::Path;

use rusqlite::Connection;

// Cada item leva o banco da versão N para a N+1. Nunca edite um item já usado: acrescente outro.
// Ids são UUID para que registros criados offline não colidam na sincronização (Fase 5).
const MIGRACOES: &[&str] = &["
    CREATE TABLE tarefas (
        id           TEXT PRIMARY KEY NOT NULL,
        titulo       TEXT NOT NULL,
        criada_em    INTEGER NOT NULL,
        concluida_em INTEGER
    ) STRICT;

    CREATE TABLE sessoes (
        id           TEXT PRIMARY KEY NOT NULL,
        tarefa_id    TEXT REFERENCES tarefas(id) ON DELETE SET NULL,
        iniciada_em  INTEGER NOT NULL,
        encerrada_em INTEGER
    ) STRICT;

    CREATE INDEX sessoes_por_tarefa ON sessoes(tarefa_id);
", "
    ALTER TABLE tarefas ADD COLUMN pai_id TEXT REFERENCES tarefas(id) ON DELETE CASCADE;
    ALTER TABLE tarefas ADD COLUMN posicao INTEGER NOT NULL DEFAULT 0;
    UPDATE tarefas SET posicao = (
        SELECT count(*) FROM tarefas AS anterior
        WHERE (anterior.criada_em, anterior.rowid) < (tarefas.criada_em, tarefas.rowid)
    );
    CREATE INDEX tarefas_por_pai ON tarefas(pai_id, posicao);

    ALTER TABLE sessoes ADD COLUMN tipo TEXT NOT NULL DEFAULT 'pomodoro'
        CHECK (tipo IN ('pomodoro', 'bloco', 'descanso'));
    ALTER TABLE sessoes ADD COLUMN planejada_ms INTEGER NOT NULL DEFAULT 1500000;
    ALTER TABLE sessoes ADD COLUMN pausada_em INTEGER;
    ALTER TABLE sessoes ADD COLUMN pausado_ms INTEGER NOT NULL DEFAULT 0;
    CREATE UNIQUE INDEX uma_sessao_aberta ON sessoes((encerrada_em IS NULL)) WHERE encerrada_em IS NULL;
", "
    -- O SQLite não altera CHECK nem NOT NULL, então a tabela é refeita.
    CREATE TABLE sessoes_nova (
        id           TEXT PRIMARY KEY NOT NULL,
        tarefa_id    TEXT REFERENCES tarefas(id) ON DELETE SET NULL,
        iniciada_em  INTEGER NOT NULL,
        encerrada_em INTEGER,
        tipo         TEXT NOT NULL CHECK (tipo IN ('pomodoro', 'bloco', 'cronometro', 'descanso')),
        planejada_ms INTEGER,
        pausada_em   INTEGER,
        pausado_ms   INTEGER NOT NULL DEFAULT 0,
        CHECK ((tipo = 'cronometro') = (planejada_ms IS NULL))
    ) STRICT;
    INSERT INTO sessoes_nova
        SELECT id, tarefa_id, iniciada_em, encerrada_em, tipo, planejada_ms, pausada_em, pausado_ms
        FROM sessoes ORDER BY rowid;
    DROP TABLE sessoes;
    ALTER TABLE sessoes_nova RENAME TO sessoes;
    CREATE INDEX sessoes_por_tarefa ON sessoes(tarefa_id);
    CREATE UNIQUE INDEX uma_sessao_aberta ON sessoes((encerrada_em IS NULL)) WHERE encerrada_em IS NULL;
", "
    CREATE TABLE sessoes_nova (
        id           TEXT PRIMARY KEY NOT NULL,
        tarefa_id    TEXT REFERENCES tarefas(id) ON DELETE SET NULL,
        iniciada_em  INTEGER NOT NULL,
        encerrada_em INTEGER,
        tipo         TEXT NOT NULL
                     CHECK (tipo IN ('pomodoro', 'bloco', 'cronometro', 'descanso', 'automatica')),
        planejada_ms INTEGER,
        pausada_em   INTEGER,
        pausado_ms   INTEGER NOT NULL DEFAULT 0,
        CHECK ((tipo IN ('cronometro', 'automatica')) = (planejada_ms IS NULL)),
        CHECK (tipo <> 'automatica' OR encerrada_em IS NOT NULL)
    ) STRICT;
    INSERT INTO sessoes_nova
        SELECT id, tarefa_id, iniciada_em, encerrada_em, tipo, planejada_ms, pausada_em, pausado_ms
        FROM sessoes ORDER BY rowid;
    DROP TABLE sessoes;
    ALTER TABLE sessoes_nova RENAME TO sessoes;
    CREATE INDEX sessoes_por_tarefa ON sessoes(tarefa_id);
    CREATE INDEX sessoes_por_fim ON sessoes(encerrada_em);
    CREATE UNIQUE INDEX uma_sessao_aberta ON sessoes((encerrada_em IS NULL)) WHERE encerrada_em IS NULL;

    CREATE TABLE atividades (
        id           TEXT PRIMARY KEY NOT NULL,
        sessao_id    TEXT NOT NULL REFERENCES sessoes(id) ON DELETE CASCADE,
        programa     TEXT NOT NULL,
        titulo       TEXT NOT NULL,
        nome         TEXT NOT NULL,
        categoria    TEXT NOT NULL CHECK (categoria IN ('trabalho', 'distracao', 'neutro')),
        iniciada_em  INTEGER NOT NULL,
        encerrada_em INTEGER NOT NULL
    ) STRICT;
    CREATE INDEX atividades_por_fim ON atividades(encerrada_em);
    CREATE INDEX atividades_por_sessao ON atividades(sessao_id);

    CREATE TABLE ajustes (
        chave TEXT PRIMARY KEY NOT NULL,
        valor TEXT NOT NULL
    ) STRICT;

    CREATE TABLE categorias (
        nome      TEXT PRIMARY KEY NOT NULL,
        categoria TEXT NOT NULL CHECK (categoria IN ('trabalho', 'distracao', 'neutro', 'ignorado'))
    ) STRICT;
    INSERT INTO categorias (nome, categoria) VALUES
        ('Lightroom', 'trabalho'), ('Photoshop', 'trabalho'), ('Premiere', 'trabalho'),
        ('After Effects', 'trabalho'), ('Audition', 'trabalho'), ('Media Encoder', 'trabalho'),
        ('Illustrator', 'trabalho'), ('InDesign', 'trabalho'), ('Adobe Bridge', 'trabalho'),
        ('Acrobat', 'trabalho'), ('Photo Mechanic', 'trabalho'), ('SmartAlbums', 'trabalho'),
        ('JPEGmini', 'trabalho'), ('FastStone', 'trabalho'), ('Capture One', 'trabalho'),
        ('DaVinci Resolve', 'trabalho'), ('Cinema 4D', 'trabalho'), ('AutoCut', 'trabalho'),
        ('OBS Studio', 'trabalho'), ('SIGI', 'trabalho'), ('Canva', 'trabalho'), ('Figma', 'trabalho'),
        ('Photopea', 'trabalho'), ('Pixieset', 'trabalho'), ('WeTransfer', 'trabalho'),
        ('Send Anywhere', 'trabalho'), ('Google Drive', 'trabalho'), ('Google Fotos', 'trabalho'),
        ('Documentos Google', 'trabalho'), ('Planilhas Google', 'trabalho'),
        ('Apresentações Google', 'trabalho'), ('Formulários Google', 'trabalho'), ('Google Docs', 'trabalho'),
        ('Google Sheets', 'trabalho'), ('Google Agenda', 'trabalho'), ('Google Calendar', 'trabalho'),
        ('Google Meet', 'trabalho'), ('Zoom', 'trabalho'), ('Gmail', 'trabalho'), ('Outlook', 'trabalho'),
        ('Word', 'trabalho'), ('Excel', 'trabalho'), ('PowerPoint', 'trabalho'), ('Notion', 'trabalho'),
        ('Obsidian', 'trabalho'), ('TickTick', 'trabalho'), ('Todoist', 'trabalho'), ('Trello', 'trabalho'),
        ('Meta Business Suite', 'trabalho'), ('Gerenciador de Anúncios', 'trabalho'),
        ('Perfil da Empresa', 'trabalho'), ('CRM', 'trabalho'), ('FotoCRM', 'trabalho'),
        ('Victor Buquera', 'trabalho'), ('Claude', 'trabalho'), ('ChatGPT', 'trabalho'), ('Gemini', 'trabalho'),
        ('GitHub', 'trabalho'), ('Supabase', 'trabalho'), ('Vercel', 'trabalho'), ('Visual Studio', 'trabalho'),
        ('Visual Studio Code', 'trabalho'), ('Antigravity', 'trabalho'), ('Windows Terminal', 'trabalho'),
        ('PowerShell', 'trabalho'),
        ('YouTube', 'distracao'), ('Netflix', 'distracao'), ('Prime Video', 'distracao'),
        ('Disney+', 'distracao'), ('HBO Max', 'distracao'), ('Globoplay', 'distracao'), ('Twitch', 'distracao'),
        ('Kick', 'distracao'), ('TikTok', 'distracao'), ('Kwai', 'distracao'), ('Instagram', 'distracao'),
        ('Facebook', 'distracao'), ('X', 'distracao'), ('Twitter', 'distracao'), ('Reddit', 'distracao'),
        ('9GAG', 'distracao'), ('Discord', 'distracao'), ('Steam', 'distracao'), ('Epic Games', 'distracao'),
        ('Battle.net', 'distracao'), ('Riot Client', 'distracao'), ('League of Legends', 'distracao'),
        ('Teamfight Tactics', 'distracao'), ('MetaTFT', 'distracao'), ('World of Warcraft', 'distracao'),
        ('Baldur''s Gate', 'distracao'), ('God of War', 'distracao'), ('Tibia', 'distracao'),
        ('WYD', 'distracao'), ('With Your Destiny', 'distracao'), ('GeForce NOW', 'distracao'),
        ('Overwolf', 'distracao'), ('Prism Launcher', 'distracao'), ('Minecraft', 'distracao'),
        ('Xbox', 'distracao'), ('G1', 'distracao'), ('UOL', 'distracao'),
        ('WhatsApp', 'neutro'), ('Telegram', 'neutro'), ('Spotify', 'neutro'), ('Pesquisa Google', 'neutro'),
        ('Google Search', 'neutro'),
        ('1Password', 'ignorado'), ('Bitwarden', 'ignorado'), ('KeePass', 'ignorado'),
        ('KeePassXC', 'ignorado'), ('LastPass', 'ignorado'), ('Dashlane', 'ignorado'),
        ('Proton Pass', 'ignorado'), ('Nubank', 'ignorado'), ('Itaú', 'ignorado'), ('Bradesco', 'ignorado'),
        ('Santander', 'ignorado'), ('Banco do Brasil', 'ignorado'), ('Banco Inter', 'ignorado'),
        ('C6 Bank', 'ignorado'), ('Internet Banking', 'ignorado'), ('PicPay', 'ignorado'),
        ('Mercado Pago', 'ignorado'), ('Bisq', 'ignorado');
", "
    -- Repete o que a sessão já diz para somar meses de atividades lendo só o índice.
    ALTER TABLE atividades ADD COLUMN automatica INTEGER NOT NULL DEFAULT 0 CHECK (automatica IN (0, 1));
    UPDATE atividades SET automatica = 1
        WHERE sessao_id IN (SELECT id FROM sessoes WHERE tipo = 'automatica');
    DROP INDEX atividades_por_fim;
    CREATE INDEX atividades_por_fim ON atividades(encerrada_em, automatica, categoria, iniciada_em);
", "
    CREATE TABLE projetos (
        id        TEXT PRIMARY KEY NOT NULL,
        nome      TEXT NOT NULL,
        cor       INTEGER NOT NULL CHECK (cor BETWEEN 0 AND 7),
        criado_em INTEGER NOT NULL
    ) STRICT;
    ALTER TABLE tarefas ADD COLUMN projeto_id TEXT REFERENCES projetos(id) ON DELETE SET NULL;
    CREATE INDEX tarefas_por_projeto ON tarefas(projeto_id);

    -- Um bit por dia, a partir do domingo.
    ALTER TABLE tarefas ADD COLUMN dias_da_semana INTEGER CHECK (dias_da_semana BETWEEN 1 AND 127);
    ALTER TABLE tarefas ADD COLUMN dia_do_mes INTEGER
        CHECK (dia_do_mes BETWEEN 1 AND 31) CHECK (dia_do_mes IS NULL OR dias_da_semana IS NULL);
    ALTER TABLE tarefas ADD COLUMN volta_em INTEGER CHECK (volta_em IS NULL OR concluida_em IS NOT NULL);
    CREATE INDEX tarefas_que_voltam ON tarefas(volta_em) WHERE volta_em IS NOT NULL;

    -- As conclusões das tarefas que já voltaram para a lista. A que ainda vale fica em tarefas.
    CREATE TABLE conclusoes (
        tarefa_id    TEXT NOT NULL REFERENCES tarefas(id) ON DELETE CASCADE,
        concluida_em INTEGER NOT NULL,
        PRIMARY KEY (tarefa_id, concluida_em)
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX conclusoes_por_data ON conclusoes(concluida_em);

    CREATE TABLE habitos (
        id        TEXT PRIMARY KEY NOT NULL,
        nome      TEXT NOT NULL,
        criado_em INTEGER NOT NULL
    ) STRICT;
    -- O dia é o do calendário local, como em 2026-12-27.
    CREATE TABLE habitos_feitos (
        habito_id TEXT NOT NULL REFERENCES habitos(id) ON DELETE CASCADE,
        dia       TEXT NOT NULL,
        PRIMARY KEY (habito_id, dia)
    ) STRICT, WITHOUT ROWID;
    CREATE INDEX habitos_feitos_por_dia ON habitos_feitos(dia);
", "
    -- As que já existiam continuam em Hoje, para nenhuma sumir da vista.
    ALTER TABLE tarefas ADD COLUMN depois INTEGER NOT NULL DEFAULT 0 CHECK (depois IN (0, 1));
    ALTER TABLE tarefas ADD COLUMN estimado_min INTEGER CHECK (estimado_min BETWEEN 1 AND 6000);
"];

/// O que foi excluído e ainda dá para desfazer. Fica só na memória: do arquivo, sai na hora.
const EXCLUIDAS: &str = "
    CREATE TEMP TABLE tarefas_excluidas AS SELECT * FROM tarefas WHERE 0;
    CREATE TEMP TABLE conclusoes_excluidas AS SELECT * FROM conclusoes WHERE 0;
    CREATE TEMP TABLE sessoes_soltas (sessao_id TEXT NOT NULL, tarefa_id TEXT NOT NULL);
    -- O que saiu junto volta junto.
    CREATE TEMP TABLE lotes (tarefa_id TEXT PRIMARY KEY NOT NULL, lote INTEGER NOT NULL);
";

pub fn abrir(caminho: &Path) -> rusqlite::Result<Connection> {
    preparar(Connection::open(caminho)?)
}

pub fn em_memoria() -> rusqlite::Result<Connection> {
    preparar(Connection::open_in_memory()?)
}

fn preparar(mut conn: Connection) -> rusqlite::Result<Connection> {
    conn.pragma_update(None, "foreign_keys", true)?;
    // Apagar um título registrado deve tirá-lo mesmo do arquivo, não só da consulta.
    conn.pragma_update(None, "secure_delete", true)?;

    let versao: i64 = conn.query_row("PRAGMA user_version", [], |linha| linha.get(0))?;
    for (indice, sql) in MIGRACOES.iter().enumerate().skip(versao as usize) {
        let transacao = conn.transaction()?;
        transacao.execute_batch(sql)?;
        transacao.pragma_update(None, "user_version", indice as i64 + 1)?;
        transacao.commit()?;
    }
    conn.pragma_update(None, "temp_store", "MEMORY")?;
    conn.execute_batch(EXCLUIDAS)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    const INSERIR_SESSAO: &str =
        "INSERT INTO sessoes (id, tarefa_id, iniciada_em, tipo) VALUES ('s1', ?1, 0, 'cronometro')";

    #[test]
    fn aceita_sessao_sem_tarefa() {
        let conn = em_memoria().unwrap();
        assert_eq!(conn.execute(INSERIR_SESSAO, [None::<&str>]).unwrap(), 1);
    }

    #[test]
    fn recusa_sessao_de_tarefa_inexistente() {
        let conn = em_memoria().unwrap();
        assert!(conn.execute(INSERIR_SESSAO, [Some("nao-existe")]).is_err());
    }

    #[test]
    fn migra_banco_da_fase_0_sem_perder_tarefas_nem_ordem() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(MIGRACOES[0]).unwrap();
        conn.execute_batch(
            "INSERT INTO tarefas (id, titulo, criada_em) VALUES ('b', 'B', 2), ('a', 'A', 1), ('c', 'C', 2);
             PRAGMA user_version = 1;",
        )
        .unwrap();

        let conn = preparar(conn).unwrap();
        let mut consulta = conn.prepare("SELECT id, posicao FROM tarefas ORDER BY posicao").unwrap();
        let linhas: Vec<(String, i64)> =
            consulta.query_map([], |l| Ok((l.get(0)?, l.get(1)?))).unwrap().map(Result::unwrap).collect();
        assert_eq!(linhas, [("a".into(), 0), ("b".into(), 1), ("c".into(), 2)]);
    }

    #[test]
    fn migra_sessoes_antigas_sem_perder_nada() {
        let ler = |conn: &Connection| -> Vec<String> {
            let sql = "SELECT concat_ws('|', id, ifnull(tarefa_id, '-'), iniciada_em, ifnull(encerrada_em, '-'),
                              tipo, ifnull(planejada_ms, '-'), ifnull(pausada_em, '-'), pausado_ms)
                       FROM sessoes ORDER BY rowid";
            conn.prepare(sql).unwrap().query_map([], |l| l.get(0)).unwrap().map(Result::unwrap).collect()
        };
        for versao in [2, 3] {
            let mut conn = Connection::open_in_memory().unwrap();
            for sql in &MIGRACOES[..versao] {
                conn.execute_batch(sql).unwrap();
            }
            conn.execute_batch(
                "INSERT INTO tarefas (id, titulo, criada_em) VALUES ('a', 'A', 1);
                 INSERT INTO sessoes VALUES ('s1', 'a', 10, 90, 'bloco', 80, NULL, 5);
                 INSERT INTO sessoes VALUES ('s2', NULL, 100, NULL, 'descanso', 300, 120, 7);",
            )
            .unwrap();
            if versao == 3 {
                conn.execute("INSERT INTO sessoes VALUES ('s3', 'a', 91, 99, 'cronometro', NULL, NULL, 0)", [])
                    .unwrap();
            }
            conn.pragma_update(None, "user_version", versao as i64).unwrap();

            let antes = ler(&conn);
            conn = preparar(conn).unwrap();
            assert_eq!(antes.len(), versao);
            assert_eq!(ler(&conn), antes);
        }
    }

    #[test]
    fn migra_tarefas_sem_projeto_nem_repeticao() {
        let conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRACOES[..5] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO tarefas (id, titulo, criada_em, concluida_em, pai_id, posicao)
                 VALUES ('a', 'A', 1, NULL, NULL, 3), ('b', 'B', 2, 9, 'a', 0);
             PRAGMA user_version = 5;",
        )
        .unwrap();

        let conn = preparar(conn).unwrap();
        let sql = "SELECT concat_ws('|', id, titulo, criada_em, ifnull(concluida_em, '-'), ifnull(pai_id, '-'),
                          posicao, ifnull(coalesce(projeto_id, dias_da_semana, dia_do_mes, volta_em), '-'))
                   FROM tarefas ORDER BY id";
        let linhas: Vec<String> =
            conn.prepare(sql).unwrap().query_map([], |l| l.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(linhas, ["a|A|1|-|-|3|-", "b|B|2|9|a|0|-"]);
    }

    #[test]
    fn migra_tarefas_para_hoje_e_sem_estimativa() {
        let conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRACOES[..6] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO tarefas (id, titulo, criada_em) VALUES ('a', 'A', 1); PRAGMA user_version = 6;",
        )
        .unwrap();

        let conn = preparar(conn).unwrap();
        let ler = |l: &rusqlite::Row<'_>| Ok((l.get(0)?, l.get(1)?, l.get(2)?));
        let linha: (String, bool, Option<u32>) =
            conn.query_row("SELECT titulo, depois, estimado_min FROM tarefas", [], ler).unwrap();
        assert_eq!(linha, ("A".into(), false, None));
    }

    #[test]
    fn migra_atividades_marcando_as_de_sessao_automatica() {
        let conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRACOES[..4] {
            conn.execute_batch(sql).unwrap();
        }
        conn.execute_batch(
            "INSERT INTO sessoes VALUES ('s1', NULL, 10, 90, 'pomodoro', 80, NULL, 0),
                                        ('s2', NULL, 100, 200, 'automatica', NULL, NULL, 0);
             INSERT INTO atividades VALUES ('a1', 's1', 'p', 't', 'n', 'trabalho', 10, 90),
                                           ('a2', 's2', 'p', 't', 'n', 'neutro', 100, 200);
             PRAGMA user_version = 4;",
        )
        .unwrap();

        let conn = preparar(conn).unwrap();
        let mut consulta = conn.prepare("SELECT id, automatica FROM atividades ORDER BY id").unwrap();
        let linhas: Vec<(String, bool)> =
            consulta.query_map([], |l| Ok((l.get(0)?, l.get(1)?))).unwrap().map(Result::unwrap).collect();
        assert_eq!(linhas, [("a1".into(), false), ("a2".into(), true)]);
    }
}
