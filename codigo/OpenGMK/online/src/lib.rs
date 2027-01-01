//! Multijugador de Reloaded Player.
//!
//! Un servidor manda: guarda las cuentas, las salas (de `MAX_JUGADORES`) y quién es administrador.
//! Los juegos solo hablan con él, nunca entre ellos, así que sirve igual en un PC, en la red de
//! casa o en internet. Lo que se envían los jugadores pasa por el servidor sin interpretarse.
//! La conexión va cifrada (`canal`). Dos amigos pueden prescindir de un servidor en internet: el del juego de
//! uno de ellos sirve para los dos (`directo`).

pub mod canal;
pub mod cliente;
pub mod codigo;
pub mod directo;
pub mod protocolo;
pub mod ritmo;
pub mod router;
pub mod servidor;
pub mod simulador;
