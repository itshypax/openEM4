//! Who made the game and what openEM4 is, rolling over the page the game has for it.
use crate::{assets,menu::Device,skin::{bold,Show,Skin}};
use egui::{vec2,Align2,Color32,FontId,Rect};
use std::{path::Path,time::Instant};

/// How high a line is on the page of the game, and how many of its units they roll in a second.
// shortcut: the speed is guessed; measure it in the game.
const LINE:f32=20.0;
const SPEED:f32=28.0;
const OWN:&str="§(3)openEM4\nFreie Software unter der MIT-Lizenz.\ngithub.com/itshypax/openEM4\n\nBilder, Töne, Karten und Regeln liest openEM4 aus\ndeiner Installation von EMERGENCY 4 Deluxe und aus deinen Mods.\nEs ändert dort nichts und bringt selbst nichts davon mit.\n\n\n§(3)EMERGENCY 4";

pub struct Credits{lines:Vec<(String,bool)>,since:Instant,
 /// How far the player has turned them on with the wheel.
 ahead:f32}
impl Credits {
 pub fn new(root:&Path)->Self{
  let theirs=assets::resolve_game_ref(root,&format!("{}/credits.txt",assets::language(root))).and_then(|file|assets::read_text(&file).ok()).unwrap_or_default();
  Credits{lines:lines(OWN).into_iter().chain(lines(&theirs)).collect(),since:Instant::now(),ahead:0.0}
 }
 /// Gives whether the player wants to go back.
 pub fn draw(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device)->bool{
  let (corner,scale)=(device.corner,device.scale);
  let clicks=skin.draw(ctx,"credits","",corner,vec2(1024.0,768.0),scale,&|path|Show::hidden(path=="boxWindow"),|ui,page|{
   let Some(window)=page.find("boxWindow") else{return};
   let field=Rect::from_min_size(corner+window.at*scale,window.size*scale);
   if ui.rect_contains_pointer(field){self.ahead-=ui.input(|input|input.smooth_scroll_delta.y)/scale;}
   let whole=self.lines.len() as f32*LINE+window.size.y;
   // They come in from below and begin again once the last is gone.
   let rolled=(self.since.elapsed().as_secs_f32()*SPEED+self.ahead+window.size.y*0.6).rem_euclid(whole);
   let painter=ui.painter().with_clip_rect(field);
   for (i,(text,heading)) in self.lines.iter().enumerate() {
    let down=window.size.y+i as f32*LINE-rolled;
    if text.is_empty()||!(-LINE..window.size.y).contains(&down){continue;}
    // Towards both edges they fade.
    let clear=((down+LINE/2.0).min(window.size.y-down-LINE/2.0)/(LINE*1.5)).clamp(0.0,1.0);
    let font=if *heading{bold(12.0*scale)}else{FontId::proportional(11.0*scale)};
    painter.text(field.center_top()+vec2(0.0,(down+LINE/2.0)*scale),Align2::CENTER_CENTER,text,font,Color32::WHITE.gamma_multiply(clear));
   }
   ui.ctx().request_repaint();
  });
  clicks.iter().any(|click|click.path=="btnCancel")
 }
}
/// Each line with whether it is a heading. The game marks those with a style in brackets.
fn lines(text:&str)->Vec<(String,bool)>{
 text.trim().lines().map(|line|{
  let styled=line.trim().strip_prefix("§(").and_then(|rest|rest.split_once(')'));
  (styled.map_or(line.trim(),|(_,text)|text.trim()).to_string(),styled.is_some())
 }).collect()
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn headings_lose_their_mark(){
  assert_eq!(lines("\r\n\r\n§(3)Programming\r\nA. Person\r\n\r\n§(3)Music"),[("Programming".into(),true),("A. Person".into(),false),(String::new(),false),("Music".into(),true)]);
 }
}
