//! The pages of the main menu with a list on them: the campaign, the saved games and the mods.
use crate::{menu::{self,Device,Kept},scripts::freeplay,skin::{Click,Item,Show,Skin}};
use egui::{pos2,vec2,Color32,Pos2,Rect,TextureHandle};
use std::{collections::HashMap,path::PathBuf};

/// A list: the row at its top and the one the player has picked.
#[derive(Default)]
pub struct Rows{first:usize,pub picked:Option<usize>}
/// A row the player clicked.
pub struct Hit{pub row:usize,pub twice:bool,pub right:bool}
impl Rows {
 /// Draws a page with its list. `show` tells how the rest of the page looks, `row` the parts of a row, and `paint` adds to a row.
 #[allow(clippy::too_many_arguments)]
 pub fn draw(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device,(page,list):(&str,&str),count:usize,show:&dyn Fn(&str)->Show,row:&dyn Fn(usize,&str)->Show,paint:&mut dyn FnMut(&mut egui::Ui,usize,&Item,Pos2))->(Vec<Click>,Option<Hit>){
  let Some((shape,line))=skin.dialog(page).and_then(|page|page.find(list)).and_then(|list|Some((list,list.inside.iter().find(|item|item.kind()=="element")?))) else{return (Vec::new(),None)};
  let (corner,scale)=(device.corner,device.scale);
  let fits=((shape.size.y/line.size.y).round() as usize).max(1);
  let last=count.saturating_sub(fits);
  self.first=self.first.min(last);
  let (first,picked)=(self.first,self.picked);
  let rest=|path:&str|match path.rsplit('/').next().unwrap_or(path) {
   "scrollDummy"=>Show::hidden(true),
   "btnScrollUp"=>Show{off:first==0,..Show::default()},
   "btnScrollDown"=>Show{off:first==last,..Show::default()},
   name if name==list=>Show::hidden(true),
   _=>show(path),
  };
  let (mut hit,mut to)=(None,first);
  let clicks=skin.draw(ctx,page,"",corner,vec2(1024.0,768.0),scale,&rest,|ui,_|{
   let field=Rect::from_min_size(corner+shape.at*scale,shape.size*scale);
   let wheel=ui.input(|input|input.raw_scroll_delta.y);
   if wheel!=0.0&&ui.rect_contains_pointer(field){to=if wheel>0.0{first.saturating_sub(1)}else{(first+1).min(last)};}
   for n in first..(first+fits).min(count) {
    let at=corner+(shape.at+line.at+vec2(0.0,(n-first) as f32*line.size.y))*scale;
    let part=|path:&str|if path=="bmpSelectedBG"{Show::hidden(picked!=Some(n))}else if path.ends_with("Selected"){Show::hidden(true)}else{row(n,path)};
    ui.push_id(n,|ui|{
     let mut clicks=Vec::new();
     skin.items(ui,&line.inside,at,scale,"",&part,&mut clicks);
     paint(ui,n,line,at);
     if let Some(click)=clicks.first(){hit=Some(Hit{row:n,twice:ui.input(|input|input.pointer.button_double_clicked(egui::PointerButton::Primary)),right:click.right});}
    });
   }
   if let Some(bar)=shape.inside.iter().find(|item|item.kind()=="slider").filter(|_|last>0) {
    let knob=skin.face_of(ui.ctx(),bar);
    let size=knob.as_ref().map_or(vec2(8.0,16.0),|knob|knob.used.size())*scale;
    let bar=Rect::from_min_size(corner+(shape.at+bar.at)*scale,bar.size*scale);
    let (from,way)=(bar.top()+size.y/2.0,bar.height()-size.y);
    if let Some(at)=ui.interact(bar,ui.id().with("bar"),egui::Sense::click_and_drag()).interact_pointer_pos(){to=(((at.y-from)/way).clamp(0.0,1.0)*last as f32).round() as usize;}
    let place=Rect::from_min_size(pos2(bar.left(),from-size.y/2.0+way*first as f32/last as f32),size);
    match knob{Some(knob)=>knob.fill(ui.painter(),place,Color32::WHITE),None=>{ui.painter().rect_filled(place,2.0,Color32::WHITE);}}
   }
  });
  for click in &clicks{match click.path.rsplit('/').next().unwrap_or(""){"btnScrollUp"=>to=first.saturating_sub(1),"btnScrollDown"=>to=(first+1).min(last),_=>{}}}
  self.first=to;
  if let Some(hit)=&hit{self.picked=Some(hit.row);}
  (clicks,hit)
 }
}
/// Asks the player in the window the game has for that. Gives his answer.
pub fn question(ctx:&egui::Context,skin:&Skin,device:&Device,text:&str)->Option<bool>{
 let show=|path:&str|if path=="textMessage"{Show::text(text)}else{Show::default()};
 let clicks=skin.draw(ctx,"question","",device.corner,vec2(1024.0,768.0),device.scale,&show,|_,_|{});
 clicks.iter().find_map(|click|match click.path.as_str(){"btnOk"=>Some(true),"btnCancel"=>Some(false),_=>None})
}

/// A mission as the list of the campaign has it: its title, how well it went if it is won, and whether it came with the Deluxe edition.
pub struct Line{pub title:String,pub won:Option<u32>,pub extra:bool}
/// What the player wants of the campaign. Missions go by their place among all.
pub enum Course{Back,Anew,Onward,Play(usize),Edit(usize)}
#[derive(Default)]
pub struct Campaign{rows:Rows,extra:bool,asks:bool}
impl Campaign {
 /// `awards` are those the player has, each with its name in the files and what he reads.
 pub fn draw(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device,lines:&[Line],awards:&[(String,String)],goes_on:bool)->Option<Course>{
  if self.asks {
   let text="Eine neue Kampagne beginnen?\nDie gewonnenen Missionen und die Auszeichnungen gehen dabei verloren.";
   let answer=question(ctx,skin,device,text)?;
   self.asks=false;
   return answer.then_some(Course::Anew);
  }
  let extra=self.extra;
  let shown:Vec<(usize,&Line)>=lines.iter().enumerate().filter(|(_,line)|line.extra==extra).collect();
  let show=|path:&str|{
   if let Some(award)=path.strip_prefix("pro/btnAward") {
    let mine=awards.iter().find(|(id,_)|id.replace(' ',"").eq_ignore_ascii_case(award));
    return Show{tip:mine.map(|(_,name)|name.clone()),..Show::hidden(mine.is_none())};
   }
   match path {
    "btnDeluxeMissions"=>Show{on:extra,..Show::hidden(lines.iter().all(|line|!line.extra))},
    "btnContinueCampaign"=>Show{off:!goes_on,..Show::default()},
    _=>Show::default(),
   }
  };
  let row=|n:usize,path:&str|{
   let line=shown[n].1;
   let pale=line.won.is_none().then_some(Color32::from_rgb(150,185,215));
   match path {
    "textIndexNormal"=>Show{tint:pale,..Show::text((n+1).to_string())},
    "textNameNormal"=>Show{tint:pale,..Show::text(line.title.clone())},
    "textEfficiencyNormal"=>Show{tint:pale,..Show::text(match line.won{Some(0)=>"Gewonnen".into(),Some(percent)=>format!("{percent} %"),None=>"-".into()})},
    "btnSelect"=>Show{tip:Some("Doppelklick startet die Mission, Rechtsklick öffnet ihre Karte im Editor.".into()),..Show::default()},
    _=>Show::default(),
   }
  };
  let (clicks,hit)=self.rows.draw(ctx,skin,device,("campaign","listMissions"),shown.len(),&show,&row,&mut |_,_,_,_|{});
  let at=|row:usize|shown.get(row).map(|line|line.0);
  if let Some(hit)=hit.filter(|hit|hit.right||hit.twice){return at(hit.row).map(if hit.right{Course::Edit}else{Course::Play});}
  for click in clicks {
   match click.path.as_str() {
    "btnOk"=>return self.rows.picked.and_then(at).map(Course::Play),
    "btnCancel"=>return Some(Course::Back),
    "btnNewCampaign"=>self.asks=true,
    "btnContinueCampaign"=>return Some(Course::Onward),
    "btnDeluxeMissions"=>(self.extra,self.rows)=(!extra,Rows::default()),
    _=>{},
   }
  }
  None
 }
}

/// What the player wants with a saved game: to take it up, to be rid of it, or to save under a name, in place of another if he picked one.
pub enum Choice{Back,Load(PathBuf),Delete(PathBuf),Save(String,Option<PathBuf>)}
/// What the player is asked before something is lost.
enum Asked{Delete(PathBuf),Replace(String,PathBuf)}
/// The page with the saved games. While a game runs it has a second tab to save.
#[derive(Default)]
pub struct Shelf{rows:Rows,saves:bool,name:String,asked:Option<Asked>,
 /// How long each was played and its picture, as far as somebody has looked.
 seen:HashMap<PathBuf,Option<(u32,TextureHandle)>>}
impl Shelf {
 /// The page on the tab to load or to save.
 pub fn new(saves:bool)->Self{Shelf{saves,..Shelf::default()}}
 /// `kept` are the games with what each is called where it has no name of its own.
 pub fn draw(&mut self,ctx:&egui::Context,skin:&Skin,device:&Device,kept:&[(String,Kept)],can_save:bool)->Option<Choice>{
  if let Some(asked)=&self.asked {
   let text=match asked {
    Asked::Delete(_)=>"Diesen Spielstand löschen?",
    Asked::Replace(..)=>skin.word("id_loadsave_reallyoverwrite","Wollen Sie diesen Spielstand wirklich überschreiben?"),
   };
   let answer=question(ctx,skin,device,text)?;
   return match self.asked.take()?{_ if !answer=>None,Asked::Delete(file)=>{self.rows.picked=None;Some(Choice::Delete(file))},Asked::Replace(name,file)=>Some(Choice::Save(name,Some(file)))};
  }
  let saves=self.saves&&can_save;
  // To save there is an empty place first.
  let ahead=usize::from(saves);
  for (_,game) in kept.iter().skip(self.rows.first.saturating_sub(ahead)).take(4) {
   if self.seen.contains_key(&game.file){continue;}
   let found=menu::glimpse(&game.file).map(|(seconds,size,pixels)|(seconds,ctx.load_texture(game.file.to_string_lossy(),egui::ColorImage::from_rgb(size,&pixels),egui::TextureOptions::LINEAR)));
   self.seen.insert(game.file.clone(),found);
  }
  let (seen,picked)=(&self.seen,self.rows.picked);
  let show=|path:&str|match path {
   "btnSelectLoad"=>Show::on(!saves),
   "btnSelectSave"=>Show{on:saves,..Show::hidden(!can_save)},
   _=>Show::default(),
  };
  let row=|n:usize,path:&str|{
   let Some((title,game))=n.checked_sub(ahead).map(|n|&kept[n]) else {
    return match path{"textNameNormal" if picked!=Some(n)=>Show::text(skin.word("id_loadsave_newsavegame","Neuer Spielstand")),path=>Show::hidden(path!="btnSelect")};
   };
   let (day,time)=freeplay::stamp(game.since);
   match path {
    "textNameNormal"=>Show{hidden:saves&&picked==Some(n),..Show::text(if game.name.is_empty(){title.clone()}else{game.name.clone()})},
    "textGameTimeNormal"=>Show::text(seen.get(&game.file).and_then(Option::as_ref).map_or("-".into(),|(seconds,_)|format!("{:02}:{:02}:{:02}",seconds/3600,seconds/60%60,seconds%60))),
    "textDateNormal"=>Show::text(day),
    "textTimeNormal"=>Show::text(time),
    "btnSelect"=>Show{tip:Some(format!("{title}\n{}Rechtsklick löscht ihn.",if saves{""}else{"Doppelklick lädt den Spielstand, "})),..Show::default()},
    _=>Show::default(),
   }
  };
  let (name,before)=(&mut self.name,self.rows.picked);
  let mut entered=false;
  let (clicks,hit)=self.rows.draw(ctx,skin,device,("saves","listSavegames"),kept.len()+ahead,&show,&row,&mut |ui,n,line,at|{
   let scale=device.scale;
   if let Some((place,(_,picture)))=line.find("bmpScreenshot").zip(n.checked_sub(ahead).and_then(|n|seen.get(&kept[n].1.file)?.as_ref())) {
    let whole=Rect::from_min_max(Pos2::ZERO,pos2(1.0,1.0));
    ui.painter().image(picture.id(),Rect::from_min_size(at+place.at*scale,place.size*scale),whole,Color32::WHITE);
   }
   if let Some(place)=line.find("textNameNormal").filter(|_|saves&&before==Some(n)) {
    let field=Rect::from_min_size(at+place.at*scale,vec2(place.size.x,24.0)*scale).translate(vec2(0.0,(place.size.y-24.0)/2.0*scale));
    let edit=ui.put(field,egui::TextEdit::singleline(name).char_limit(menu::NAME).hint_text("Name").font(egui::FontId::proportional(10.5*scale)));
    if ui.memory(|memory|memory.focused().is_none())&&!edit.lost_focus(){edit.request_focus();}
    entered=edit.lost_focus()&&ui.input(|input|input.key_pressed(egui::Key::Enter));
   }
  });
  let game=|row:usize|row.checked_sub(ahead).and_then(|n|kept.get(n)).map(|(_,game)|game);
  if let Some(hit)=hit {
   if hit.right{self.asked=game(hit.row).map(|game|Asked::Delete(game.file.clone()));return None;}
   if saves&&before!=Some(hit.row){self.name=game(hit.row).map_or(String::new(),|game|game.name.clone());}
   if hit.twice&&!saves{return game(hit.row).map(|game|Choice::Load(game.file.clone()));}
  }
  let mut done=entered;
  for click in clicks {
   match click.path.as_str() {
    "btnSelectLoad"|"btnSelectSave"=>(self.saves,self.rows)=(click.path=="btnSelectSave",Rows::default()),
    "btnCancel"=>return Some(Choice::Back),
    "btnOk"=>done=true,
    _=>{},
   }
  }
  let row=self.rows.picked.filter(|_|done)?;
  match (game(row),saves) {
   (game,true)=>{
    let name=self.name.trim().to_string();
    // A name that is taken means the game that has it.
    let other=kept.iter().map(|(_,game)|game).find(|game|!name.is_empty()&&game.name.to_lowercase()==name.to_lowercase());
    match game.or(other) {
     Some(game)=>{self.asked=Some(Asked::Replace(name,game.file.clone()));None},
     None=>Some(Choice::Save(name,None)),
    }
   },
   (game,false)=>game.map(|game|Choice::Load(game.file.clone())),
  }
 }
}

/// A mod as its list has it: what it is called, by whom, what they say about it, and the file with its icon.
#[derive(Clone,Debug,Default,PartialEq)]
pub struct About{pub name:String,pub author:String,pub comment:String,pub icon:PathBuf}
/// The list of mods. Gives the one the player wants, or `None` in it to go back.
pub fn mods(rows:&mut Rows,ctx:&egui::Context,skin:&Skin,device:&Device,all:&[About])->Option<Option<usize>>{
 let chosen=rows.picked.and_then(|i|all.get(i));
 let show=|path:&str|match path {
  "textAuthor"=>Show::text(chosen.map_or(if all.is_empty(){"Im Ordner Mods des Spiels liegt noch keine Mod mit Karten.".into()}else{String::new()},|about|format!("Autor: {}",about.author))),
  "textComment"=>Show::text(chosen.map_or("",|about|&about.comment)),
  _=>Show::default(),
 };
 let row=|n:usize,path:&str|if path=="textNameNormal"{Show::text(all[n].name.clone())}else{Show::default()};
 let (clicks,hit)=rows.draw(ctx,skin,device,("mods","listMods"),all.len(),&show,&row,&mut |ui,n,line,at|{
  let picture=skin.picture(ui.ctx(),&all[n].icon.to_string_lossy());
  if let Some((place,picture))=line.find("bmpIcon").zip(picture){picture.fill(ui.painter(),Rect::from_min_size(at+place.at*device.scale,place.size*device.scale),Color32::WHITE);}
 });
 if let Some(hit)=hit.filter(|hit|hit.twice){return Some(Some(hit.row));}
 clicks.iter().find_map(|click|match click.path.as_str(){"btnOk"=>rows.picked.map(Some),"btnCancel"=>Some(None),_=>None})
}

#[cfg(test)]
mod tests {
 use super::*;
 /// Clicks a place on a page and gives what the page made of it.
 fn click<T>(ctx:&egui::Context,time:&mut f64,at:(f32,f32),draw:&mut dyn FnMut(&egui::Context,&Device)->Option<T>)->Option<T>{
  let device=Device{corner:Pos2::ZERO,scale:1.0};
  let pos=pos2(at.0,at.1);
  let press=|pressed|egui::Event::PointerButton{pos,button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
  let mut got=None;
  for events in [vec![egui::Event::PointerMoved(pos)],vec![press(true)],vec![press(false)],Vec::new()] {
   // Far enough apart that two clicks are no double click.
   *time+=0.5;
   let input=egui::RawInput{time:Some(*time),screen_rect:Some(Rect::from_min_size(Pos2::ZERO,vec2(1024.0,768.0))),events,..Default::default()};
   let _=ctx.run(input,|ctx|got=draw(ctx,&device).or(got.take()));
  }
  got
 }
 #[test] fn the_list_of_the_campaign_scrolls_and_starts_what_is_picked(){
  let skin=Skin::of(&[("campaign",r#"<dialog><button id="btnOk" x="0" y="500" width="100" height="30"/><button id="btnDeluxeMissions" x="200" y="500" width="100" height="30"/>
   <button id="btnScrollDown" x="400" y="200" width="16" height="16"/><em3missionlist id="listMissions" x="100" y="100" width="300" height="60">
   <element id="mission" x="0" y="0" width="300" height="30"><button id="btnSelect" x="0" y="0" width="300" height="30"/></element></em3missionlist></dialog>"#)]);
  let lines:Vec<Line>=(0..6).map(|n|Line{title:n.to_string(),won:None,extra:n>3}).collect();
  let (mut page,ctx,mut time)=(Campaign::default(),egui::Context::default(),0.0);
  crate::skin::dress(&ctx);
  let mut tap=|at|click(&ctx,&mut time,at,&mut |ctx,device|page.draw(ctx,&skin,device,&lines,&[],true));
  // Nothing is picked yet.
  assert!(tap((50.0,515.0)).is_none());
  for at in [(408.0,208.0),(200.0,145.0)]{assert!(tap(at).is_none());}
  assert!(matches!(tap((50.0,515.0)),Some(Course::Play(2))));
  for at in [(250.0,515.0),(200.0,145.0)]{assert!(tap(at).is_none());}
  assert!(matches!(tap((50.0,515.0)),Some(Course::Play(5))));
 }
 #[test] fn a_saved_game_is_replaced_only_after_a_question(){
  let skin=Skin::of(&[("saves",r#"<dialog><button id="btnOk" x="0" y="500" width="100" height="30"/><em3savegamelist id="listSavegames" x="100" y="100" width="300" height="180">
   <element id="savegame" x="0" width="300" height="60"><statictext id="textNameNormal" x="70" y="2" width="155" height="45"/><button id="btnSelect" x="0" y="0" width="60" height="60"/></element></em3savegamelist></dialog>"#),
   ("question",r#"<dialog><button id="btnOk" x="0" y="600" width="100" height="30"/><button id="btnCancel" x="200" y="600" width="100" height="30"/></dialog>"#)]);
  let kept=[("Karte".to_string(),Kept{file:"a.save".into(),since:std::time::UNIX_EPOCH,name:"Alt".into()})];
  let (mut page,ctx,mut time)=(Shelf::new(true),egui::Context::default(),0.0);
  crate::skin::dress(&ctx);
  let mut tap=|at|click(&ctx,&mut time,at,&mut |ctx,device|page.draw(ctx,&skin,device,&kept,true));
  // Nothing is picked yet, and nothing can be clicked before it was drawn once.
  assert!(tap((50.0,515.0)).is_none());
  // The empty place saves at once, the one below asks.
  assert!(tap((110.0,110.0)).is_none());
  assert!(matches!(tap((50.0,515.0)),Some(Choice::Save(name,None)) if name.is_empty()));
  for at in [(110.0,170.0),(50.0,515.0),(250.0,615.0),(50.0,515.0)]{assert!(tap(at).is_none());}
  assert!(matches!(tap((50.0,615.0)),Some(Choice::Save(name,Some(file))) if name=="Alt"&&file==PathBuf::from("a.save")));
 }
}
