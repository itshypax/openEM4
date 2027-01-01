//! The windows of a game several play: the waiting room, whose turn it is to call a vehicle, and how well each has done.
use egui::{vec2,Color32,FontId,Rect};
use crate::{coop::{Room,LINE},hud::{modal,Action,View},menu::Device,skin::{Show,Skin}};

/// The file has the green in its own notation.
const READY:Color32=Color32::from_rgb(0,192,0);
const TURN:Color32=Color32::from_rgb(255,210,60);
#[derive(Default)]
pub struct Team {line:String,
 /// How many stars the player has been told of, and whether he has seen how all did.
 told:u32,pub seen:bool,
 /// Whether the window with the turns is folded away.
 folded:bool}
impl Team {
 /// The waiting room, before the game begins.
 pub fn wait(&mut self,ctx:&egui::Context,skin:&Skin,view:&View,room:&Room)->Vec<Action>{
  let mut actions=Vec::new();
  let hosts=room.you==0;
  if skin.dialog("lobby").is_none(){return if hosts{vec![Action::Begin]}else{actions};}
  ctx.layer_painter(egui::LayerId::background()).rect_filled(ctx.screen_rect(),0.0,Color32::from_black_alpha(160));
  let Device{corner,scale}=Device::new(ctx);
  let you=room.seats.get(room.you).is_some_and(|seat|seat.ready);
  let show=|path:&str|{
   if path=="boxConnecting"{return Show::hidden(true);}
   let path=path.trim_start_matches("boxLobby/");
   let row=path.trim_start_matches(|c:char|!c.is_ascii_digit()).parse::<usize>().ok();
   let seat=row.and_then(|row|room.seats.get(row));
   match path.trim_end_matches(|c:char|c.is_ascii_digit()) {
    "textPlayerName"=>seat.map_or(Show::hidden(true),|seat|Show::text(&seat.name)),
    "bmpReadyRed"=>Show::hidden(seat.is_none_or(|seat|seat.ready)),
    "bmpReadyGreen"=>Show::hidden(seat.is_none_or(|seat|!seat.ready)),
    "btnReadyState"=>Show::hidden(seat.is_none()||row!=Some(room.you)),
    "btnReadyStateHelp"=>Show::hidden(seat.is_none()||row==Some(room.you)),
    "btnKick"=>Show::hidden(seat.is_none()||!hosts),
    "textLabelKick"=>Show::hidden(!hosts),
    "bmpHighlight"=>Show::hidden(row!=Some(room.you)),
    "textWelcome"=>Show::text(skin.word("id_multiplayer_welcome","Warteraum von %s").replacen("%s",&room.title,1)),
    "textPassword"=>Show::text(view.open.as_ref().map_or(String::new(),|(addresses,port,_)|addresses.first().map_or(String::new(),|own|format!("Adresse: {own}:{port}")))),
    "btnReady"=>Show{tint:you.then_some(READY),..Show::hidden(hosts)},
    "btnStart"=>Show{off:!room.ready(),..Show::hidden(!hosts)},
    "scrollChat"=>Show::hidden(true),
    _=>Show::default(),
   }
  };
  let line=&mut self.line;
  let clicks=skin.draw(ctx,"lobby","",corner,vec2(1024.0,768.0),scale,&show,|ui,page|{
   let place=|path:&str|page.place(path).map(|field|Rect::from_min_size(corner+field.min.to_vec2()*scale,field.size()*scale));
   if let Some(field)=place("scrollChat") {
    let painter=ui.painter().with_clip_rect(field);
    let mut low=field.bottom();
    for text in view.talk.iter().rev() {
     let words=painter.layout(text.clone(),FontId::proportional(11.5*scale),Color32::WHITE,field.width()-24.0*scale);
     low-=words.size().y;
     if low<field.top(){break;}
     painter.galley(egui::pos2(field.left(),low),words,Color32::WHITE);
    }
   }
   if let Some(field)=place("editChat") {
    let edit=ui.put(field,egui::TextEdit::singleline(line).frame(false).font(FontId::proportional(10.5*scale)).text_color(Color32::WHITE).char_limit(LINE));
    if edit.lost_focus()&&ui.input(|input|input.key_pressed(egui::Key::Enter)){actions.push(Action::Say(std::mem::take(line)));edit.request_focus();}
   }
  });
  for click in &clicks {
   match click.path.trim_start_matches("boxLobby/") {
    "btnCancel"=>actions.push(Action::Alone),
    "btnStart"=>actions.push(Action::Begin),
    "btnSendChat"=>actions.push(Action::Say(std::mem::take(&mut self.line))),
    path if path.starts_with("btnKick")=>if let Ok(seat)=path[7..].parse(){actions.push(Action::Expel(seat));},
    path if !hosts&&(path=="btnReady"||path.starts_with("btnReadyState")&&!path.contains("Help"))=>actions.push(Action::Ready(!you)),
    _=>{},
   }
  }
  actions
 }
 /// Whose turn it is, where the supervisor shows when he speaks. Who has it can pass.
 pub fn turns(&mut self,ctx:&egui::Context,skin:&Skin,room:&Room,scale:f32,top:f32)->Option<Action>{
  let size=vec2(222.0,161.0);
  let corner=ctx.screen_rect().right_top()+vec2(-size.x*scale,top);
  let (mine,folded)=(room.turn.0==room.you,self.folded);
  let show=|path:&str|match path {
   "btnOpen"=>Show::hidden(!folded),
   "btnClose"=>Show::hidden(folded),
   "boxMPAlarm"=>Show::hidden(folded||!mine),
   "boxMP"=>Show::hidden(folded||mine),
   "boxMPAlarm/textCountdown"=>Show::text(format!("{}:{:02}",room.turn.1/60,room.turn.1%60)),
   path=>match path.strip_prefix("boxMP/player").and_then(|row|row.parse::<usize>().ok()) {
    Some(row)=>room.seats.get(row).map_or(Show::hidden(true),|seat|Show{tint:(row==room.turn.0).then_some(TURN),..Show::text(&seat.name)}),
    None=>Show::default(),
   },
  };
  // Folded away only its handle is left, at the edge.
  let corner=if folded{corner+vec2((size.x-13.0)*scale,0.0)}else{corner};
  let click=skin.draw(ctx,"turn","",corner,if folded{vec2(13.0,size.y)}else{size},scale,&show,|_,_|{}).into_iter().next()?;
  match click.path.as_str(){"btnOpen"=>self.folded=false,"btnClose"=>self.folded=true,"boxMPAlarm/btnNext"=>return Some(Action::Pass),_=>{}}
  None
 }
 /// Tells the player of a star that is new to him.
 pub fn honour(&mut self,ctx:&egui::Context,skin:&Skin,room:&Room,scale:f32){
  let stars=room.seats.get(room.you).map_or(0,|seat|seat.stars);
  if stars<=self.told||skin.dialog("award").is_none(){return;}
  // The file has it blink, beginning with nothing to be seen.
  if !modal(ctx,skin,"award",scale,&|path|Show{tint:path.ends_with("textMessage").then_some(Color32::WHITE),..Show::default()}).is_empty(){self.told=stars;}
 }
 /// How well each did, the best first.
 pub fn ranking(&mut self,ctx:&egui::Context,skin:&Skin,room:&Room,scale:f32){
  let mut seats:Vec<_>=room.seats.iter().collect();
  seats.sort_by_key(|seat|std::cmp::Reverse(seat.stars));
  let show=|path:&str|{
   let (above,part)=path.rsplit_once('/').unwrap_or(("",path));
   let row=|path:&str|path.rsplit('/').next().and_then(|name|name.strip_prefix("player")).and_then(|row|row.parse::<usize>().ok());
   if row(part).is_some_and(|row|row>=seats.len()){return Show::hidden(true);}
   let Some((row,seat))=row(above).and_then(|row|Some((row,seats.get(row)?))) else{return Show::default()};
   match part {
    "textRank"=>Show::text((row+1).to_string()),
    "textName"=>Show::text(&seat.name),
    "textStars"=>Show::text(seat.stars.to_string()),
    _=>Show::hidden(part.strip_prefix("bmpStar").and_then(|star|star.parse::<u32>().ok()).is_some_and(|star|star>=seat.medals)),
   }
  };
  self.seen|=skin.dialog("players").is_none()||modal(ctx,skin,"players",scale,&show).iter().any(|click|click.path.ends_with("btnContinue"));
 }
}
/// What the control display says about each.
pub fn standing(skin:&Skin,room:&Room)->Vec<String>{
 room.seats.iter().filter(|seat|seat.stars>0).map(|seat|match seat.stars {
  1=>skin.word("id_multiplay_reportawardstate_1","%s: 1 Auszeichnung").replacen("%s",&seat.name,1),
  stars=>skin.word("id_multiplay_reportawardstate_more","%s: %d Auszeichnungen").replacen("%d",&stars.to_string(),1).replacen("%s",&seat.name,1),
 }).collect()
}
