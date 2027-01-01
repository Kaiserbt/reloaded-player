//! Cuántas imágenes del combate pueden ir en camino a la vez.
//!
//! Pocas de más y la distancia quita fluidez; muchas de más y hacen cola en una conexión floja: todo llega
//! tarde, también las teclas. Se mira cuánto tarda cada una y se compara con lo que tardan sin cola.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const IMAGEN: f64 = 33.0;
/// Siempre se puede esta cantidad, o las que llenan una ida y vuelta sin cola: con menos, la imagen iría a tirones.
const MINIMO: f64 = 2.0;
const MAXIMO: f64 = 12.0;
/// Lo que puede tardar de más, en milisegundos, antes de creer que hay cola.
const COLA: f64 = 45.0;
/// Cada cuánto se olvida lo que tardaban sin cola: la conexión puede haber cambiado.
const MEMORIA: Duration = Duration::from_secs(8);

pub struct Ritmo {
    enviadas: VecDeque<Instant>,
    caben: f64,
    /// El menor tiempo de los dos últimos periodos de `MEMORIA`.
    menor: [f64; 2],
    periodo: Option<Instant>,
    bajada: Option<Instant>,
}

impl Default for Ritmo {
    fn default() -> Self {
        Self { enviadas: VecDeque::new(), caben: 3.0, menor: [f64::MAX; 2], periodo: None, bajada: None }
    }
}

impl Ritmo {
    pub fn cabe(&self) -> bool {
        self.enviadas.len() < self.caben as usize
    }

    pub fn enviada(&mut self, ahora: Instant) {
        self.enviadas.push_back(ahora);
    }

    /// El otro ya tiene la más antigua. Devuelve lo que tardó en saberse, en milisegundos.
    pub fn vista(&mut self, ahora: Instant) -> f64 {
        let Some(salio) = self.enviadas.pop_front() else { return 0.0 };
        let ms = ahora.duration_since(salio).as_secs_f64() * 1000.0;
        if self.periodo.map_or(true, |p| ahora.duration_since(p) > MEMORIA) {
            self.periodo = Some(ahora);
            self.menor = [f64::MAX, self.menor[0]];
        }
        self.menor[0] = self.menor[0].min(ms);
        let base = self.menor[0].min(self.menor[1]);
        if ms > base + COLA {
            // una vez por cada ida y vuelta: las que ya van en camino tardarán lo mismo
            if self.bajada.map_or(true, |b| salio > b) {
                self.bajada = Some(ahora);
                self.caben = (self.caben * 0.75).max((base / IMAGEN).round().clamp(MINIMO, MAXIMO));
            }
        } else {
            self.caben = (self.caben + 0.1).min((base / IMAGEN + 2.0).clamp(MINIMO + 1.0, MAXIMO));
        }
        ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 40 segundos por una conexión de `kbps` y `ida` ms: imágenes por segundo y lo que tardan (media y 9 de cada 10).
    fn probar(kbps: f64, ida: f64, antes: bool) -> (f64, f64, f64) {
        let cero = Instant::now();
        let en = |ms: f64| cero + Duration::from_secs_f64(ms / 1000.0);
        let (mut r, mut libre, mut vista) = (Ritmo::default(), 0.0f64, 2.0 * ida);
        let mut camino: VecDeque<(f64, f64)> = VecDeque::new();
        let (mut tardan, mut n) = (Vec::new(), 0u32);
        for paso in 0..1200 {
            let t = f64::from(paso) * IMAGEN;
            while camino.front().map_or(false, |c| c.1 + ida <= t) {
                let (salio, llega) = camino.pop_front().unwrap();
                r.vista(en(llega + ida));
                vista += (llega + ida - salio - vista) * 0.125;
                tardan.push(llega - salio);
            }
            let cabe = if antes { camino.len() < (3 + (vista / IMAGEN) as usize).min(12) } else { r.cabe() };
            if cabe {
                n += 1;
                // casi todas son pequeñas y de vez en cuando cambia media pantalla
                let bytes = if n % 40 < 3 { 45_000.0 } else { 7_000.0 };
                libre = libre.max(t) + bytes * 8.0 / kbps;
                r.enviada(en(t));
                camino.push_back((t, libre + ida));
            }
        }
        tardan.sort_by(f64::total_cmp);
        let parte = |p: usize| tardan[tardan.len() * p / 100];
        (f64::from(n) / 39.6, parte(50), parte(90))
    }

    #[test]
    fn sin_cola_y_fluido() {
        for (kbps, ida) in [(1000.0, 40.0), (1500.0, 40.0), (2500.0, 40.0), (3000.0, 80.0), (20_000.0, 40.0), (20_000.0, 100.0)] {
            let (a, b) = (probar(kbps, ida, true), probar(kbps, ida, false));
            println!("{kbps} kbps, ida {ida}: antes {:.0} im/s, {:.0}/{:.0} ms; ahora {:.0} im/s, {:.0}/{:.0} ms", a.0, a.1, a.2, b.0, b.1, b.2);
            assert!(b.1 <= a.1 + 1.0 && b.2 <= a.2 + 1.0);
            assert!(b.0 > a.0 * 0.8, "pierde demasiada fluidez");
        }
    }
}
