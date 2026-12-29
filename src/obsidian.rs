//! O resumo de cada dia, numa seção da nota do dia no Obsidian.

use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::{self, Read, Write as _};
use std::path::{Path, PathBuf};

use crate::categorias::Categoria;
use crate::comandos::{Ajustes, Erro, Foco};
use crate::resumo::{Balanco, Data, TempoDaTarefa, horario_da_faixa, melhor_trecho};
use crate::texto::{contar, duracao_curta, enumerar, tempo_de_uso};

const PASTA: &str = "Diário";
const SECAO: &str = "## Resumo do Foco";
const PASTA_DO_DIARIO: &str = "pasta_do_diario";
const RESUMO_NO_OBSIDIAN: &str = "resumo_no_obsidian";
/// O último dia já tratado, tenha ele ganhado resumo ou não.
const RESUMIDO_ATE: &str = "resumido_ate";
const USOS: usize = 5;
/// Menos que isto de foco e de distração não vale uma nota.
const MINIMO_MS: i64 = 60_000;

impl Foco {
    pub(crate) fn resumo_no_obsidian(&self) -> Result<bool, Erro> {
        Ok(self.ajuste(RESUMO_NO_OBSIDIAN)?.as_deref() != Some("desligado"))
    }

    pub(crate) fn definir_resumo_no_obsidian(&self, ligado: bool) -> Result<Ajustes, Erro> {
        if ligado && !self.resumo_no_obsidian()? {
            self.guardar_ajuste(RESUMIDO_ATE, &self.ontem()?)?;
        }
        self.guardar_ajuste(RESUMO_NO_OBSIDIAN, if ligado { "ligado" } else { "desligado" })?;
        self.consultar_ajustes()
    }

    pub(crate) fn pasta_do_diario(&self) -> Result<Option<PathBuf>, Erro> {
        let escolhida = self.ajuste(PASTA_DO_DIARIO)?.map(PathBuf::from);
        Ok(escolhida.or_else(|| self.cofre.as_ref().map(|cofre| cofre.join(PASTA))))
    }

    pub(crate) fn definir_pasta_do_diario(&self, pasta: &Path) -> Result<Ajustes, Erro> {
        // Um caminho relativo mudaria de lugar conforme de onde o Foco fosse aberto.
        let valida = pasta.is_absolute() && pasta.is_dir();
        let Some(texto) = pasta.to_str().filter(|_| valida) else {
            return Err(Erro::PastaNaoEncontrada(pasta.into()));
        };
        self.guardar_ajuste(PASTA_DO_DIARIO, texto)?;
        self.consultar_ajustes()
    }

    pub(crate) fn gravar_resumos(&self) -> Result<Vec<String>, Erro> {
        let Some(pasta) = self.pasta_do_diario()? else { return Ok(vec![]) };
        let (ontem, ate) = (self.ontem()?, self.ajuste(RESUMIDO_ATE)?);
        if ate.as_ref() == Some(&ontem) || !self.resumo_no_obsidian()? {
            return Ok(vec![]);
        }

        let mut gravados = vec![];
        for dia in self.historico()? {
            let falta = dia.texto <= ontem && ate.as_ref().is_none_or(|ate| dia.texto > *ate);
            if falta
                && let Some(resumo) = self.resumo_do_dia(&dia)?
                && acrescentar(&pasta, &dia.texto, &resumo)?
            {
                gravados.push(dia.texto);
            }
        }
        self.guardar_ajuste(RESUMIDO_ATE, &ontem)?;
        Ok(gravados)
    }

    fn ontem(&self) -> Result<String, Erro> {
        Ok(self.ultimos_dias(2)?.swap_remove(0).texto)
    }

    /// Nulo se não aconteceu nada que valha a pena contar.
    fn resumo_do_dia(&self, dia: &Data) -> Result<Option<String>, Erro> {
        let balanco = self.balanco(dia.inicio, dia.fim)?;
        let habitos: Vec<_> = self.habitos_do_dia(dia)?.iter().map(|nome| literal(nome)).collect();
        let sem_tempo = balanco.foco_ms.max(balanco.distracao_ms) < MINIMO_MS;
        if sem_tempo && balanco.tarefas_concluidas == 0 && habitos.is_empty() {
            return Ok(None);
        }

        let mut texto = format!("{SECAO}\n\n{}", numeros(&balanco));
        if let Some((faixas, foco_ms)) = melhor_trecho(&self.faixas(dia)?) {
            let (de, ate) = (horario_da_faixa(faixas.start), horario_da_faixa(faixas.end));
            let foco = duracao_curta(foco_ms);
            _ = writeln!(texto, "- **Melhor trecho:** {de} a {ate}, com {foco} de foco");
        }
        if !habitos.is_empty() {
            _ = writeln!(texto, "- **Hábitos:** {}", enumerar(&habitos));
        }

        let mut em_foco = self.tempo_por_tarefa(dia.inicio, dia.fim)?;
        let mut concluidas = vec![];
        for (id, titulo) in self.titulos_concluidos(dia.inicio, dia.fim)? {
            let tempo = em_foco.iter().position(|tarefa| tarefa.id == id).map(|qual| em_foco.remove(qual));
            concluidas.push(linha_da_tarefa(&titulo, tempo.as_ref()));
        }
        let em_andamento = em_foco.iter().map(|tarefa| linha_da_tarefa(&tarefa.titulo, Some(tarefa)));

        let usos = self.usos(dia.inicio, dia.fim)?;
        let mut onde: Vec<_> = usos
            .iter()
            .take(USOS)
            .map(|uso| {
                let tipo = match uso.categoria {
                    Categoria::Distracao => " (distração)",
                    Categoria::Neutro => " (neutro)",
                    _ => "",
                };
                format!("{}: {}{tipo}", literal(&uso.nome), tempo_de_uso(uso.total_ms))
            })
            .collect();
        if let Some(outros @ [_, ..]) = usos.get(USOS..) {
            let total_ms = outros.iter().map(|uso| uso.total_ms).sum();
            onde.push(format!("e mais {}, somando {}", outros.len(), tempo_de_uso(total_ms)));
        }

        for (titulo, linhas) in [
            ("Tarefas concluídas", concluidas),
            ("Em andamento", em_andamento.collect()),
            ("Onde o tempo foi", onde),
        ] {
            if !linhas.is_empty() {
                _ = write!(texto, "\n### {titulo}\n\n- {}\n", linhas.join("\n- "));
            }
        }
        Ok(Some(texto))
    }
}

fn numeros(balanco: &Balanco) -> String {
    let mut texto = format!("- **Foco:** {}", duracao_curta(balanco.foco_ms));
    if balanco.pomodoros > 0 {
        _ = write!(texto, ", com {}", contar(balanco.pomodoros, "pomodoro", "pomodoros"));
    }
    if let Some(nota) = balanco.nota {
        _ = write!(texto, "\n- **Nota de foco:** {nota} de 100");
        if balanco.distracao_ms > 0 {
            _ = write!(texto, ", com {} de distração", tempo_de_uso(balanco.distracao_ms));
        }
    }
    texto + "\n"
}

fn linha_da_tarefa(titulo: &str, tempo: Option<&TempoDaTarefa>) -> String {
    let tempo = tempo.map(|tarefa| format!(" ({} de foco)", tempo_de_uso(tarefa.foco_ms)));
    literal(titulo) + &tempo.unwrap_or_default()
}

/// O nome de um site vem do título da página: ele não pode criar links, imagens ou etiquetas no cofre.
fn literal(texto: &str) -> String {
    let mut saida = String::with_capacity(texto.len());
    for letra in texto.chars() {
        if "\\`*_[]<>#~=$%|^".contains(letra) {
            saida.push('\\');
        }
        saida.push(if letra.is_control() { ' ' } else { letra });
    }
    saida
}

/// Só escreve no fim da nota, que pode estar aberta no Obsidian. Falso se ela já tinha um resumo.
fn acrescentar(pasta: &Path, data: &str, resumo: &str) -> Result<bool, Erro> {
    let nota = pasta.join(format!("{data}.md"));
    let acrescentar = || -> io::Result<bool> {
        let mut arquivo = OpenOptions::new().read(true).append(true).create(true).open(&nota)?;
        let mut existente = Vec::new();
        arquivo.read_to_end(&mut existente)?;
        let existente = String::from_utf8_lossy(&existente);
        if existente.lines().any(|linha| linha.trim_end() == SECAO) {
            return Ok(false);
        }
        let antes = match &*existente {
            "" => format!("# {data}\n\n"),
            existente if existente.ends_with('\n') => "\n".into(),
            _ => "\n\n".into(),
        };
        arquivo.write_all((antes + resumo).as_bytes())?;
        Ok(true)
    };
    acrescentar().map_err(|erro| Erro::Obsidian { nota: nota.clone(), erro })
}
