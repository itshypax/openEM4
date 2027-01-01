//! The interface of the game: where its dialog files put buttons, pictures and texts, drawn over the map. A mod brings files
//! and pictures of its own. Places are in the units of these files, whose screen is 1024 wide and 768 high.
use std::{cell::RefCell,collections::HashMap,path::{Path,PathBuf},rc::Rc};
use egui::{pos2,vec2,Align,Align2,Color32,FontFamily,FontId,Pos2,Rect,TextureHandle,TextureId,Vec2};
use crate::{assets,scripts};

/// How high the screen is the files are made for.
pub const HIGH:f32=768.0;
const FOLDER:&str="mod:UI/Game/";
/// The frame for windows the game has none for, and how much of it is its corners.
const FRAME:(&str,f32)=("mod:UI/Game/Notice/background_nobtn.dds",26.0);
/// The first page of the main menu, the one for what its buttons lead to, and two that have one of their own.
const DEVICE:[(&str,&str);10]=[("mainmenu","MainMenu/mainmenu.xml"),("page","MainMenu/Freeplay/freeplaymenu.xml"),("options","MainMenu/Options/optionsmenu.xml"),("credits","MainMenu/Credits/credits.xml"),
 ("campaign","MainMenu/Campaign/campaignmenu.xml"),("mods","MainMenu/Mods/modsmenu.xml"),("saves","MainMenu/LoadSave/loadsavemenu.xml"),("question","MainMenu/notice.xml"),("meet","Multiplayer/matchmaking.xml"),("create","Multiplayer/createserver.xml")];
/// The font for headings and buttons.
pub fn bold(size:f32)->FontId{FontId::new(size,FontFamily::Name("bold".into()))}

/// The letters of a font of the game, in the units of the dialogs.
#[derive(Clone,Copy,Debug,PartialEq)]
struct Type{face:&'static str,shadow:bool,
 /// How high a capital is, how much of the line is free above it, how high the line is and how far apart two lines are.
 capital:f32,above:f32,line:f32,pitch:f32,
 /// How much is free before the first letter.
 before:f32}
impl Type {
 /// `height` scales the letters, `gap` is what a file adds between two lines.
 fn of(font:&str,height:f32,gap:f32)->Type{
  let name=font.rsplit('/').next().unwrap_or("");
  // Measured in the pictures of the fonts and the files beside them that tell where each letter is.
  let (capital,above,line)=match name {
   "arial_7"=>(7.0,5.0,18.0),"arial_7_noshadow"=>(7.0,2.0,12.0),"arial_8"|"arial_8_bold"|""=>(8.0,6.0,20.0),"arial_8_noshadow"|"arial_8_bold_noshadow"=>(8.0,3.0,14.0),
   "arial_10"|"arial_10_bold"=>(10.0,6.0,22.0),"arial_11"=>(17.0,4.0,27.0),"arial_12_bold"=>(12.0,6.0,25.0),"arial_black_9"=>(14.0,7.0,27.0),"arial_black_11"=>(17.0,9.0,33.0),
   "arial_black_12_bold"=>(12.0,9.0,29.0),"arial_black_13"=>(21.0,11.0,41.0),"arial_black_16"=>(25.0,14.0,50.0),"mainfont"|"mainfont_noshadow"=>(9.0,4.0,17.0),"mainmenu"=>(20.0,6.0,34.0),
   "small"=>(10.0,5.0,20.0),"default"=>(7.0,3.0,13.0),"frank_med_14_bold_stretch"=>(13.0,9.0,32.0),
   // A font of a mod: a point is four thirds of a unit, and the lines are like those of the game.
   other=>{let points=other.split(|c:char|!c.is_ascii_digit()).find_map(|part|part.parse::<f32>().ok()).unwrap_or(8.0);(points,points*0.5,points*2.0)},
  };
  Type{face:if name.contains("black"){"black"}else if name.contains("bold")||name.starts_with("main")||name.starts_with("frank"){"bold"}else{""},shadow:!name.contains("noshadow"),
   capital:capital*height,above:above*height,line:line*height,pitch:(line+gap/10.0).max(capital)*height,
   before:capital*height*if name.contains("noshadow")||name.starts_with("main"){0.1}else{0.36}}
 }
 fn font(&self,scale:f32)->FontId{
  // Capitals of Arial are this much of its size.
  let size=self.capital/0.716*scale;
  if self.face.is_empty(){FontId::proportional(size)}else{FontId::new(size,FontFamily::Name(self.face.into()))}
 }
 /// Writes a text into a field as the game does.
 fn write(&self,painter:&egui::Painter,text:&str,field:Rect,align:Align2,wraps:bool,scale:f32,colour:Color32){
  let (mut font,field)=(self.font(scale),if align.x()==Align::Min{field.with_min_x(field.left()+self.before*scale)}else{field});
  let lay=|font:&FontId,wraps:bool|{
   let format=egui::TextFormat{font_id:font.clone(),color:colour,line_height:Some(self.pitch*scale),..Default::default()};
   let mut job=egui::text::LayoutJob::single_section(text.into(),format);
   job.halign=align.x();
   job.wrap.max_width=if wraps{field.width()}else{f32::INFINITY};
   painter.layout_job(job)
  };
  let mut words=lay(&font,wraps);
  // The letters of the game stand closer together than ours, so a line that fits there is made to fit here.
  if field.width()>1.0&&words.size().x>field.width(){font.size*=(field.width()/words.size().x).max(0.6);words=lay(&font,wraps);}
  let Some(base)=words.rows.iter().find_map(|row|row.glyphs.first()).map(|glyph|glyph.pos.y) else{return};
  let high=(self.pitch*words.rows.len().saturating_sub(1) as f32+self.line)*scale;
  let top=match align.y(){Align::Min=>field.top(),Align::Center=>field.center().y-high/2.0,Align::Max=>field.bottom()-high};
  let at=pos2(match align.x(){Align::Min=>field.left(),Align::Center=>field.center().x,Align::Max=>field.right()},top+(self.above+self.capital)*scale-base);
  if self.shadow{painter.galley_with_override_text_color(at+Vec2::splat(scale*0.8),words.clone(),Color32::from_black_alpha((colour.a() as u32*3/5) as u8));}
  painter.galley(at,words,colour);
 }
}
/// Writes as the game does in its lists.
pub fn write(painter:&egui::Painter,text:&str,field:Rect,align:Align2,scale:f32){Type::of("arial_8_bold",1.0,0.0).write(painter,text,field,align,false,scale,Color32::WHITE);}
/// How an item looks, by itself or in one of the states of a button.
#[derive(Clone,Debug,PartialEq)]
struct Look{image:String,
 /// How much of the picture belongs to it, from its upper left corner.
 cut:Vec2,tint:Color32,text:String,align:Align2,letters:Type,colour:Color32,
 /// How much of the field stays free of text: left, top, right and bottom.
 margin:[f32;4]}
/// One entry of a dialog file. Its place is that inside the one it lies in.
#[derive(Clone,Debug)]
pub struct Item{pub id:String,kind:String,pub at:Vec2,pub size:Vec2,look:Look,states:Vec<(String,Look)>,tip:String,pub inside:Vec<Item>}
impl Item {
 pub fn kind(&self)->&str{&self.kind}
 /// The item a path such as `passengers/seat0` leads to. Steps in between may be left out.
 pub fn find(&self,path:&str)->Option<&Item>{
  let (step,rest)=path.split_once('/').map_or((path,None),|(step,rest)|(step,Some(rest)));
  if let Some(item)=self.inside.iter().find(|item|item.id.eq_ignore_ascii_case(step)){return rest.map_or(Some(item),|rest|item.find(rest));}
  self.inside.iter().find_map(|item|item.find(path))
 }
 /// Where an item is in the whole dialog.
 pub fn place(&self,path:&str)->Option<Rect>{
  fn seek(item:&Item,from:Vec2,wanted:*const Item)->Option<Rect>{
   item.inside.iter().find_map(|inner|{let at=from+inner.at;if std::ptr::eq(inner,wanted){Some(Rect::from_min_size(at.to_pos2(),inner.size))}else{seek(inner,at,wanted)}})
  }
  seek(self,Vec2::ZERO,self.find(path)?)
 }
 /// The button of the dialog itself that is at this place.
 pub fn button_at(&self,at:Pos2)->Option<&str>{
  self.inside.iter().find(|item|item.kind.contains("button")&&Rect::from_min_size(item.at.to_pos2(),item.size).contains(at)).map(|item|item.id.as_str())
 }
}

type Fields=HashMap<String,String>;
/// The tags of a file with their fields, each with whether it opens a group and whether it closes one.
/// The files of the game are not quite XML: some have words between the tags and end what they never began.
fn tags(text:&str)->Vec<(String,Fields,bool,bool)>{
 let (mut found,mut rest)=(Vec::new(),text);
 while let Some(at)=rest.find('<') {
  // The game also leaves things out as in a script.
  if let Some(off)=rest[..at].find("/*"){rest=rest[off..].find("*/").map_or("",|end|&rest[off+end+2..]);continue;}
  rest=&rest[at+1..];
  if rest.starts_with("!--"){rest=rest.find("-->").map_or("",|end|&rest[end+3..]);continue;}
  let Some(end)=rest.find('>') else{break};
  let (tag,after)=(&rest[..end],&rest[end+1..]);
  rest=after;
  if tag.starts_with(['?','!']){continue;}
  if let Some(name)=tag.strip_prefix('/'){found.push((name.trim().to_lowercase(),Fields::new(),false,true));continue;}
  let (body,alone)=tag.strip_suffix('/').map_or((tag,false),|body|(body,true));
  let (name,mut left)=body.trim().split_once(char::is_whitespace).unwrap_or((body.trim(),""));
  let mut fields=Fields::new();
  while let Some((key,value))=left.split_once('=') {
   let Some((value,next))=value.trim_start().strip_prefix('"').and_then(|value|value.split_once('"')) else{break};
   fields.insert(key.trim().to_lowercase(),value.trim().to_string());
   left=next;
  }
  found.push((name.to_lowercase(),fields,!alone,alone));
 }
 found
}
/// Colours are written as `rrggbb` or `rrggbb:aa`.
fn colour(text:&str)->Option<Color32>{
 let (solid,cover)=text.split_once(':').unwrap_or((text,"ff"));
 let (rgb,cover)=(u32::from_str_radix(solid.trim(),16).ok()?,u8::from_str_radix(cover.trim(),16).ok()?);
 Some(Color32::from_rgba_unmultiplied((rgb>>16) as u8,(rgb>>8) as u8,rgb as u8,cover))
}
/// Reads a dialog. `sheet` gives the text of a file of styles, `texts` what the player reads for an id.
pub fn read(text:&str,sheet:&dyn Fn(&str)->Option<String>,texts:&HashMap<String,String>)->Option<Item>{
 fn learn(text:&str,sheet:&dyn Fn(&str)->Option<String>,styles:&mut HashMap<String,Fields>,deep:usize){
  for (name,fields,..) in tags(text) {
   match name.as_str() {
    "stylesheet" if deep<4=>if let Some(more)=fields.get("file").and_then(|file|sheet(file)){learn(&more,sheet,styles,deep+1);},
    "define"=>{let mut own=fields;if let Some(id)=own.remove("id"){styles.insert(id.to_lowercase(),own);}},
    _=>{},
   }
  }
 }
 fn whole(fields:&Fields,styles:&HashMap<String,Fields>,deep:usize)->Fields{
  let mut all=Fields::new();
  for style in fields.get("call").into_iter().flat_map(|call|call.split(';')).filter_map(|name|styles.get(&name.trim().to_lowercase())).filter(|_|deep<8){all.extend(whole(style,styles,deep+1));}
  all.extend(fields.iter().map(|(key,value)|(key.clone(),value.clone())));
  all
 }
 let look=|fields:&Fields|{
  let has=|key:&str|fields.get(key).map_or("",String::as_str);
  let font=has("font").to_lowercase();
  let written=has("text");
  let margin=["left","top","right","bottom"].map(|side|has(&format!("textmargin{side}")).parse().unwrap_or(0.0));
  let cut=|key:&str|has(key).parse().ok().filter(|&size:&f32|size>0.0).unwrap_or(4096.0);
  Look{image:has("image").into(),cut:vec2(cut("imagewidth"),cut("imageheight")),tint:colour(has("imagecolor")).unwrap_or(Color32::WHITE),
   text:if let Some(text)=texts.get(&written.to_lowercase()){text.clone()}else if written.starts_with("ID_")||written.starts_with('('){String::new()}else{written.into()},
   align:Align2([match has("texthalign"){"right"=>Align::Max,"center"|""=>Align::Center,_=>Align::Min},match has("textvalign"){"bottom"=>Align::Max,"center"|""=>Align::Center,_=>Align::Min}]),
   letters:Type::of(&font,has("textheight").parse().unwrap_or(1.0),has("charspacev").parse().unwrap_or(0.0)),colour:colour(has("textcolor")).or_else(||colour(has("color"))).unwrap_or(Color32::WHITE),margin}
 };
 const STATES:[&str;6]=["normal","highlighted","pressed","true","false","disabled"];
 let mut styles=HashMap::new();
 learn(text,sheet,&mut styles,0);
 let mut stack:Vec<Item>=Vec::new();
 for (name,fields,opens,closes) in tags(text) {
  if ["define","stylesheet"].contains(&name.as_str()){continue;}
  if !(closes&&!opens&&fields.is_empty()&&stack.iter().any(|item|item.kind==name)) {
   let all=whole(&fields,&styles,0);
   let number=|key:&str|all.get(key).and_then(|value|value.parse::<f32>().ok()).unwrap_or(0.0);
   let tip=all.get("tooltip").and_then(|id|texts.get(&id.to_lowercase())).cloned().unwrap_or_default();
   stack.push(Item{id:all.get("id").cloned().unwrap_or_default(),kind:name.clone(),at:vec2(number("x"),number("y")),size:vec2(number("width"),number("height")),look:look(&all),states:Vec::new(),tip,inside:Vec::new()});
   if opens{continue;}
  }
  // Whatever was left open inside ends with it.
  while let Some(item)=stack.pop() {
   let done=item.kind==name;
   let Some(parent)=stack.last_mut() else{return Some(item)};
   if STATES.contains(&item.kind.as_str()) {
    let mut look=item.look;
    // Some states have their picture and their text as items of their own.
    for inner in item.inside {
     if look.image.is_empty(){look.image=inner.look.image.clone();}
     if look.text.is_empty()&&!inner.look.text.is_empty() {
      let right=parent.size.x-inner.at.x-inner.size.x;
      look=Look{image:look.image,cut:look.cut,tint:look.tint,margin:[inner.at.x,inner.at.y,right,0.0],..inner.look};
     }
    }
    parent.states.push((item.kind,look));
   }else{parent.inside.push(item);}
   if done{break;}
  }
 }
 // A file that is cut off still shows what it had.
 while stack.len()>1 {let item=stack.pop()?;stack.last_mut()?.inside.push(item);}
 stack.pop()
}

/// A picture of the interface and how much of it, from its upper left corner, is not empty.
#[derive(Clone)]
pub struct Picture{handle:TextureHandle,pub used:Rect}
impl Picture {
 pub fn id(&self)->TextureId{self.handle.id()}
 fn part(&self,area:Rect)->Rect{let whole=self.handle.size_vec2();Rect::from_min_max((area.min.to_vec2()/whole).to_pos2(),(area.max.to_vec2()/whole).to_pos2())}
 /// Draws what is not empty into a field.
 pub fn fill(&self,painter:&egui::Painter,field:Rect,tint:Color32){painter.image(self.id(),field,self.part(self.used),tint);}
 /// Draws as much as fits, from the upper left corner and `scale` times as large.
 pub fn lay(&self,painter:&egui::Painter,field:Rect,scale:f32,tint:Color32){
  let shown=(field.size()/scale).min(self.handle.size_vec2());
  painter.image(self.id(),Rect::from_min_size(field.min,shown*scale),self.part(Rect::from_min_size(Pos2::ZERO,shown)),tint);
 }
}

/// How an item is to show now. What is left alone stays as the file has it.
#[derive(Clone,Default)]
pub struct Show{
 /// For a plain field, how much of it is filled, from its foot, 0 to 1.
 pub level:Option<f32>,
 pub hidden:bool,pub on:bool,pub off:bool,pub text:Option<String>,pub tint:Option<Color32>,pub tip:Option<String>,pub glows:bool,
 /// A picture in place of its own, the one for when the pointer is on it and the one for when it is pressed or on.
 pub pictures:[Option<Picture>;3]}
impl Show {
 pub fn hidden(hidden:bool)->Show{Show{hidden,..Show::default()}}
 pub fn text(text:impl Into<String>)->Show{Show{text:Some(text.into()),..Show::default()}}
 pub fn on(on:bool)->Show{Show{on,..Show::default()}}
}
/// What the player clicked, with the left button or the right.
pub struct Click{pub path:String,pub right:bool}

#[derive(Default)]
pub struct Skin{root:PathBuf,own:RefCell<HashMap<String,Option<Rc<Item>>>>,
 /// Where the windows of mods can be clicked. The map keeps the clicks between that, as some of them cover the whole screen.
 held:RefCell<Vec<Rect>>,
 /// All texts of game and mod, which their windows take theirs from.
 words:HashMap<String,String>,pictures:RefCell<HashMap<String,Option<Picture>>>,dialogs:HashMap<&'static str,Item>,
 /// The folder with the pictures of a vehicle or a person, by the prototype in small letters.
 faces:HashMap<String,PathBuf>,
 /// What lies in a vehicle, by its prototype: what the player reads and its picture.
 gear:HashMap<String,Vec<(String,PathBuf)>>,
 /// What persons hold: the picture and the name of it.
 tools:HashMap<String,(String,String)>,
 /// Which file shows whom, by the prototype and what is wanted of it.
 chosen:RefCell<HashMap<String,Option<String>>>}
/// The folders two steps below one, in the order of the game.
fn grandchildren(folder:&Path)->Vec<PathBuf>{
 let below=|folder:&Path|{let mut all:Vec<PathBuf>=std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry|entry.path()).filter(|path|path.is_dir()).collect();all.sort();all};
 below(folder).iter().flat_map(|group|below(group)).collect()
}
/// Which of these pictures shows a person best: many come as man and woman, and with the better clothing of later missions.
fn likeness(names:&[String],prototype:&str)->Option<usize>{
 let file=prototype.rsplit(['/','\\']).next().unwrap_or(prototype);
 let woman=["_f.","_f_","fem"].iter().any(|part|file.contains(part));
 let (upgraded,dog)=(file.contains("upgraded"),file.starts_with("rescuedog"));
 (0..names.len()).max_by_key(|&i|{
  let has=|part:&str|names[i].split(['_','.']).any(|word|word==part);
  (usize::from(has("fem")==woman)+usize::from(has("up")==upgraded)+usize::from(has("dog")==dog),std::cmp::Reverse(i))
 })
}
impl Skin {
 /// The dialogs of these files with the texts of game and mod in them.
 fn dialogs(root:&Path,texts:&HashMap<String,String>,wanted:&[(&'static str,&str)])->HashMap<&'static str,Item>{
  let file=|name:&str|assets::resolve_game_ref(root,name).and_then(|path|assets::read_text(&path).ok());
  // Where a mod has one that cannot be read, that of the game does.
  let mut dialogs=wanted.iter().filter_map(|&(name,path)|Some((name,[FOLDER,"base:UI/Game/"].into_iter().find_map(|folder|read(&file(&format!("{folder}{path}"))?,&file,texts))?))).collect();
  Self::mute(&mut dialogs);
  dialogs
 }
 fn texts(root:&Path)->HashMap<String,String>{
  // A mod often brings only the texts it changes.
  [assets::base_data(root),Some(root.to_path_buf())].into_iter().flatten()
   .flat_map(|data|{
    // It has some names twice, and what stands in the file for the window is meant there.
    let mut files=scripts::files(&data.join(assets::language(&data)),"xml");
    files.sort_by_key(|file|!file.ends_with("strings.xml"));
    files
   }).filter_map(|file|assets::read_text(&file).ok())
   .flat_map(|text|scripts::strings(&text)).map(|(key,text)|(key,text.replace("\\n","\n"))).collect()
 }
 /// The pages of the main menu.
 pub fn menu(root:&Path)->Skin{
  let words=Self::texts(root);
  let dialogs=Self::dialogs(root,&words,&DEVICE);
  Skin{root:root.into(),dialogs,words,..Skin::default()}
 }
 /// The page with the settings without the rows for the voice of the player, which openEM4 does not listen to. The last row moves up to them.
 fn mute(dialogs:&mut HashMap<&'static str,Item>){
  let Some(rows)=dialogs.get_mut("options").and_then(|page|page.inside.iter_mut().find(|item|item.id=="boxGameOptions")) else{return};
  let high=|rows:&Item,id:&str|rows.inside.iter().find(|item|item.id==id).map(|item|item.at.y);
  let Some((last,voice))=high(rows,"textVoiceOnOffTitle").zip(high(rows,"textVoiceTitle")) else{return};
  rows.inside.retain(|item|item.id!="textVoiceTitle"&&item.id!="btnVoice");
  for item in rows.inside.iter_mut().filter(|item|item.id.contains("VoiceOnOff")){item.at.y-=last-voice;}
 }
 /// The page while a map loads.
 pub fn loading(root:&Path)->Skin{
  let words=Self::texts(root);
  let mut dialogs=Self::dialogs(root,&words,&[("loading","Loading/loading.xml")]);
  // Mods replace its pictures but leave the page as it is.
  fn theirs(item:&mut Item){
   if let Some(path)=item.look.image.strip_prefix("base:"){item.look.image=format!("mod:{path}");}
   item.inside.iter_mut().for_each(theirs);
  }
  dialogs.values_mut().for_each(theirs);
  Skin{root:root.into(),dialogs,words,..Skin::default()}
 }
 pub fn load(root:&Path)->Skin{
  let file=|name:&str|assets::resolve_game_ref(root,name).and_then(|path|assets::read_text(&path).ok());
  let texts=Self::texts(root);
  let mut dialogs=Self::dialogs(root,&texts,&[("navigator","Navigator/navigator.xml"),("browser","VehicleBrowser/VehicleBrowser.xml"),("airlift","TransevacMenu/TransEvacMenu.xml"),("info","VehicleBrowser/VehicleInfo.xml"),("about","VehicleBrowser/AddInfo.xml"),("infobar","InfoBar/infobar.xml"),("radar","radar/radar.xml"),("supervisor","Supervisor/supervisor.xml"),
   ("won","MissionResult/MissionSucceeded.xml"),("lost","MissionResult/MissionFailed.xml"),("finished","MissionResult/FreeplayFinished.xml"),("named","MissionResult/NewHighscore.xml"),("ranks","MissionResult/ShowLocalHighscore.xml"),("control","BaseWindow/basewindow.xml"),("notice","Tutorial/TutorialNotice.xml"),("trade","Freeplay/FreeplayBuySell.xml"),("earning","Freeplay/Earning.xml"),("leave","Freeplay/FreeplayQuit.xml"),("lobby","Multiplayer/lobby.xml"),("turn","Supervisor/mpalarm.xml"),("players","MissionResult/FreeplayMPScore.xml"),("award","Notice/NoticeAwardMP.xml"),DEVICE[0],DEVICE[1],DEVICE[2],DEVICE[6],DEVICE[7]]);
  // The game has the third camera button above the map and not beside the other two.
  if let Some(buttons)=dialogs.get_mut("radar").and_then(|dialog|dialog.inside.iter_mut().find(|item|item.id=="radarbox")) {
   let row=buttons.inside.iter().find(|item|item.id=="radar_position1").map(|item|item.at.y);
   if let Some((third,row))=buttons.inside.iter_mut().find(|item|item.id=="radar_position3").zip(row){third.at.y=row;}
  }
  let names:HashMap<String,String>=["base:","mod:"].into_iter().filter_map(|from|file(&format!("{from}Lang/de/infotexts.xml"))).flat_map(|text|scripts::strings(&text)).collect();
  let (mut faces,mut gear)=(HashMap::new(),HashMap::new());
  for data in [assets::base_data(root),Some(root.to_path_buf())].into_iter().flatten() {
   let sheets=|kind:&str|grandchildren(&data.join("Units").join(kind)).into_iter().filter_map(|folder|{let text=assets::read_text(&assets::resolve_game_ref(&folder,"unit.xml").unwrap_or(folder.join("unit.xml"))).ok()?;Some((folder,text))}).collect::<Vec<_>>();
   let tools:HashMap<String,PathBuf>=std::fs::read_dir(data.join("Units/Equipment")).into_iter().flatten().flatten().map(|entry|entry.path())
    .filter_map(|folder|Some((assets::attribute(&assets::read_text(&folder.join("unit.xml")).ok()?,0,"unit","id")?.to_lowercase(),folder.join("icon.dds")))).collect();
   for (folder,text) in sheets("Vehicles").into_iter().chain(sheets("Personnel")) {
    let list=text.rfind("<equipment>").map_or("",|at|text[at..].split("</equipment>").next().unwrap_or(""));
    let inside:Vec<(String,PathBuf)>=list.match_indices("<unit ").filter_map(|(at,_)|assets::attribute(list,at,"unit","id")).filter_map(|id|{
     let id=id.to_lowercase();
     Some((names.get(&format!("id_name_{id}")).cloned().unwrap_or_default(),tools.get(&id)?.clone()))
    }).collect();
    for prototype in text.match_indices("<prototype ").filter_map(|(at,_)|assets::attribute(&text,at,"prototype","name")).map(str::to_lowercase) {
     gear.insert(prototype.clone(),inside.clone());
     faces.insert(prototype,folder.clone());
    }
   }
  }
  let mut tools=HashMap::new();
  for text in ["base:","mod:"].into_iter().filter_map(|from|file(&format!("{from}Specs/portraits.xml"))) {
   for (at,_) in text.match_indices("<portrait ") {
    let field=|name:&str|assets::attribute(&text,at,"portrait",name);
    let Some((name,picture))=field("prototype").zip(field("big")).filter(|(_,picture)|picture.contains(':')) else{continue};
    let (name,picture)=(name.to_uppercase(),picture.to_string());
    let title=field("text").unwrap_or_default().to_lowercase();
    let title=texts.get(&format!("id_portrait_{title}")).or(names.get(&format!("id_name_{title}"))).cloned().unwrap_or_else(||if name=="SHEARS"{"Rettungsschere".into()}else{String::new()});
    tools.insert(name,(picture,title));
   }
  }
  Skin{root:root.into(),dialogs,faces,gear,tools,words:texts,..Skin::default()}
 }
 /// A text of game or mod by its id in small letters, or another where there is none.
 pub fn word<'a>(&'a self,id:&str,other:&'a str)->&'a str{self.words.get(id).map_or(other,String::as_str)}
 #[cfg(test)]
 pub fn of(dialogs:&[(&'static str,&str)])->Skin{Skin{dialogs:dialogs.iter().filter_map(|&(name,text)|Some((name,read(text,&|_|None,&HashMap::new())?))).collect(),..Skin::default()}}
 /// The picture of a vehicle or a person. `kind` is `big`, `icon` or `browser`, the last two in the states `on`, `ov`, `cl` and `dis`.
 pub fn face(&self,ctx:&egui::Context,prototype:&str,kind:&str,state:&str)->Option<Picture>{
  let key=format!("{prototype}|{kind}|{state}");
  let known=self.chosen.borrow().get(&key).cloned();
  let path=known.unwrap_or_else(||{
   let prototype=prototype.to_lowercase();
   let folder=self.faces.get(&prototype);
   let mut names:Vec<String>=folder.and_then(|folder|std::fs::read_dir(folder).ok()).into_iter().flatten().flatten().map(|entry|entry.file_name().to_string_lossy().to_lowercase())
    .filter(|name|name.starts_with(kind)&&name.ends_with(".dds")&&(state.is_empty()||name.trim_end_matches(".dds").ends_with(&format!("_{state}")))).collect();
   names.sort();
   let path=likeness(&names,&prototype).zip(folder).map(|(i,folder)|folder.join(&names[i]).to_string_lossy().into_owned());
   self.chosen.borrow_mut().insert(key,path.clone());
   path
  });
  self.picture(ctx,&path?)
 }
 /// The three pictures of a button for a vehicle or a person.
 pub fn button(&self,ctx:&egui::Context,prototype:&str,kind:&str)->[Option<Picture>;3]{["on","ov","cl"].map(|state|self.face(ctx,prototype,kind,state))}
 pub fn gear(&self,prototype:&str)->&[(String,PathBuf)]{self.gear.get(&prototype.to_lowercase()).map_or(&[],Vec::as_slice)}
 pub fn tool(&self,ctx:&egui::Context,name:&str)->Option<Picture>{self.picture(ctx,&self.tools.get(name)?.0)}
 pub fn tool_name(&self,name:&str)->&str{self.tools.get(name).map_or("",|tool|&tool.1)}
 pub fn dialog(&self,name:&str)->Option<&Item>{self.dialogs.get(name)}
 /// How much of a dialog its picture named `background` fills.
 pub fn extent(&self,ctx:&egui::Context,name:&str)->Option<Vec2>{
  let back=self.dialog(name)?.find("background")?;
  Some(back.at+self.picture(ctx,&back.look.image).map_or(back.size,|picture|picture.used.max.to_vec2()))
 }
 /// Whether a window of a mod takes a click here.
 pub fn holds(&self,at:Pos2)->bool{self.held.borrow().iter().any(|field|field.contains(at))}
 pub fn let_go(&self){self.held.borrow_mut().clear();}
 /// Draws a window of a mod where its file has it on a screen of four to three, on a wider one by the edge that is nearer.
 pub fn foreign(&self,ctx:&egui::Context,number:usize,dialog:&scripts::Dialog,scale:f32,told:&mut Vec<Told>){
  let known=self.own.borrow().get(&dialog.file).cloned();
  let item=known.unwrap_or_else(||{
   let file=|name:&str|assets::resolve_game_ref(&self.root,name).and_then(|path|assets::read_text(&path).ok());
   let item=file(&dialog.file).and_then(|text|read(&text,&file,&self.words)).map(Rc::new);
   self.own.borrow_mut().insert(dialog.file.clone(),item.clone());
   item
  });
  let Some(item)=item.filter(|item|dialog.shows(&item.id)) else{return};
  let corner=beside(ctx.screen_rect(),item.at,item.size,scale);
  let show=|path:&str|{let part=path.rsplit('/').next().unwrap_or(path);Show{hidden:!dialog.shows(part),text:dialog.text(part).map(str::to_owned),on:dialog.on(part),..Show::default()}};
  let mut reached=Vec::new();
  reach(&item.inside,corner,scale,&|part|dialog.shows(part),&mut reached);
  self.held.borrow_mut().extend(reached.iter().map(|part|part.0));
  egui::Area::new(egui::Id::new(("mod dialog",number))).fixed_pos(corner).constrain(false).show(ctx,|ui|{
   let mut clicks=Vec::new();
   self.items(ui,&item.inside,corner,scale,"",&show,&mut clicks);
   for click in clicks.iter().filter(|click|!click.right) {
    let part=click.path.rsplit('/').next().unwrap_or(&click.path);
    told.push(Told{number,window:item.id.clone(),part:part.into(),toggles:reached.iter().any(|(_,item)|item.id==part&&item.kind=="togglebutton"),typed:None});
   }
   for (field,edit) in reached.iter().filter(|(_,item)|item.kind=="textedit") {
    let mut words=dialog.text(&edit.id).unwrap_or_default().to_owned();
    let look=egui::TextEdit::singleline(&mut words).frame(false).font(edit.look.letters.font(scale)).text_color(edit.look.colour);
    if ui.put(*field,look).changed(){told.push(Told{number,window:item.id.clone(),part:edit.id.clone(),toggles:false,typed:Some(words)});}
   }
  });
 }
 pub fn picture(&self,ctx:&egui::Context,path:&str)->Option<Picture>{
  if path.is_empty(){return None;}
  if let Some(known)=self.pictures.borrow().get(path){return known.clone();}
  // The window of the supervisor names the picture of its frame without the ending.
  let bare=||(!path.rsplit('/').next().unwrap_or(path).contains('.')).then(||assets::resolve_game_ref(&self.root,&format!("{path}.dds"))).flatten();
  let file=assets::resolve_game_ref(&self.root,path).or_else(bare).or_else(||Some(PathBuf::from(path)).filter(|file|file.is_absolute()));
  let picture=file.and_then(|file|assets::decode_image(&file).ok()).and_then(|(width,height,pixels)|{
   let seen=|(at,pixel):(usize,&[u8])|(pixel[3]>8).then_some((at as u32%width,at as u32/width));
   let used=pixels.chunks_exact(4).enumerate().filter_map(seen).fold(Rect::NOTHING,|used,(x,y)|used.union(Rect::from_min_size(pos2(x as f32,y as f32),vec2(1.0,1.0))));
   // A mod blanks a picture to be rid of a button, but for traces.
   used.is_positive().then(||Picture{handle:ctx.load_texture(path,egui::ColorImage::from_rgba_unmultiplied([width as usize,height as usize],&pixels),egui::TextureOptions::LINEAR),used})
  });
  self.pictures.borrow_mut().insert(path.into(),picture.clone());
  picture
 }
 /// The picture an item has when nobody touches it.
 pub fn face_of(&self,ctx:&egui::Context,item:&Item)->Option<Picture>{
  let look=item.states.iter().find(|state|state.0=="normal").map_or(&item.look,|state|&state.1);
  self.picture(ctx,&look.image).map(|picture|Picture{used:picture.used.intersect(Rect::from_min_size(Pos2::ZERO,look.cut)),..picture})
 }
 /// Draws a dialog with its upper left corner at `corner`, `scale` times as large as its file says. `size` is the part of it that
 /// is a window; the map keeps the clicks beside that. `part` is the box in it to draw, or nothing for all. `more` draws what the file leaves to the game.
 pub fn draw(&self,ctx:&egui::Context,name:&str,part:&str,corner:Pos2,size:Vec2,scale:f32,show:&dyn Fn(&str)->Show,more:impl FnOnce(&mut egui::Ui,&Item))->Vec<Click>{
  let Some(dialog)=self.dialog(name).and_then(|dialog|if part.is_empty(){Some(dialog)}else{dialog.find(part)}) else{return Vec::new()};
  egui::Area::new(egui::Id::new(("dialog",name))).fixed_pos(corner).constrain(false).show(ctx,|ui|{
   ui.allocate_exact_size(size*scale,egui::Sense::click());
   let mut clicks=Vec::new();
   self.items(ui,&dialog.inside,corner,scale,"",show,&mut clicks);
   more(ui,dialog);
   clicks
  }).inner
 }
 /// The first of a list lies on top of the others.
 pub fn items(&self,ui:&mut egui::Ui,items:&[Item],corner:Pos2,scale:f32,above:&str,show:&dyn Fn(&str)->Show,clicks:&mut Vec<Click>){
  for (i,item) in items.iter().enumerate().rev() {
   let path=format!("{above}{}",item.id);
   let wanted=show(&path);
   if wanted.hidden{continue;}
   let at=corner+item.at*scale;
   let [given,hovered,pressed]=&wanted.pictures;
   let own=|name:&str|item.states.iter().find(|state|state.0==name).map(|state|&state.1);
   let idle=own("normal").or(own("false")).unwrap_or(&item.look);
   let button=item.kind.contains("button");
   let mut field=Rect::from_min_size(at,item.size*scale);
   let picture=|look:&Look|self.picture(ui.ctx(),&look.image);
   // Some buttons are written down as a single dot and are as large as their picture.
   if item.size.x<=1.0{if let Some(picture)=given.clone().or_else(||picture(idle)){field=Rect::from_min_size(at,picture.used.max.to_vec2()*scale);}}
   let (mut look,mut given)=(idle,given);
   if button {
    let press=ui.interact(field,ui.id().with((&path,i)),if wanted.off{egui::Sense::hover()}else{egui::Sense::click()});
    let shown=if wanted.off{(own("disabled"),None)}else if press.is_pointer_button_down_on(){(own("pressed"),pressed.as_ref())}else if wanted.on{(own("true").or(own("pressed")),pressed.as_ref())}else if press.hovered(){(own("highlighted"),hovered.as_ref())}else{(None,None)};
    look=shown.0.unwrap_or(idle);
    if shown.1.is_some(){given=&wanted.pictures[if press.is_pointer_button_down_on()||wanted.on{2}else{1}];}
    if press.clicked()||press.secondary_clicked(){clicks.push(Click{path:path.clone(),right:press.secondary_clicked()});}
    let tip=wanted.tip.as_deref().unwrap_or(&item.tip);
    if !tip.is_empty(){press.on_hover_text(tip);}
   }
   let tint=wanted.tint.unwrap_or(look.tint);
   if let Some(picture)=given.clone().or_else(||picture(look)) {
    // White dots are stretched to a plain field, all else is as large as it was drawn.
    if picture.handle.size_vec2().max_elem()<=8.0{ui.painter().rect_filled(field.with_min_y(field.bottom()-field.height()*wanted.level.unwrap_or(1.0)),0.0,tint);}
    // A Dortmund mod draws its buttons twice as large as they are, which would cover what is beside them, and the game one of its waiting room wider.
    else if button&&given.is_none()&&item.size.x>1.0&&picture.used.size().min_elem()>0.0&&{let many=picture.used.size()/item.size;many.min_elem()>=1.5||many.x>=1.5&&(many.y-1.0).abs()<0.1}{picture.fill(ui.painter(),field,tint);}
    // Pictures of people are higher than their seats.
    else{picture.lay(ui.painter(),if given.is_some()&&button{field.expand2(vec2(1.0,5.0)*scale).with_min_x(field.left()).with_min_y(field.top())}else{Rect::from_min_size(at,look.cut*scale)},scale,tint);}
   }else if button&&wanted.text.is_some(){ui.painter().rect_filled(field,2.0,Color32::from_rgb(20,85,175));}
   // Most files write what is on a button only with its normal state.
   let text=wanted.text.as_deref().unwrap_or(if look.text.is_empty(){&idle.text}else{&look.text});
   if !text.is_empty()&&!matches!(item.kind.as_str(),"box"|"textedit") {
    let (painter,colour)=(ui.painter().with_clip_rect(field.expand(2.0*scale)),wanted.tint.unwrap_or(look.colour));
    let [left,top,right,bottom]=look.margin;
    let inner=Rect::from_min_max(field.min+vec2(left,top)*scale,field.max-vec2(right,bottom)*scale);
    let room=inner.height()>(look.letters.pitch+look.letters.line)*scale;
    look.letters.write(&painter,text,inner,look.align,room||button&&wanted.text.is_some(),scale,colour);
   }
   if wanted.glows{glow(ui.painter(),field);}
   self.items(ui,&item.inside,at,scale,&format!("{path}/"),show,clicks);
  }
 }
 /// A button of egui on the plate the buttons of the game have.
 pub fn plate(&self,ui:&mut egui::Ui,add:impl FnOnce(&mut egui::Ui)->egui::Response)->egui::Response{
  let [on,over,down]=["on","ov","cl"].map(|state|self.picture(ui.ctx(),&format!("mod:UI/Game/Notice/button_{state}.dds")));
  let (Some(on),Some(over),Some(down))=(on,over,down) else{return add(ui)};
  let behind=ui.painter().add(egui::Shape::Noop);
  let button=ui.scope(|ui|{
   let looks=&mut ui.visuals_mut().widgets;
   for look in [&mut looks.inactive,&mut looks.hovered,&mut looks.active,&mut looks.open]{(look.weak_bg_fill,look.bg_stroke)=(Color32::TRANSPARENT,egui::Stroke::NONE);}
   // The plates have a slanted corner, which the text must not reach.
   let padding=&mut ui.spacing_mut().button_padding;
   *padding=vec2(padding.x*2.5,padding.y*2.0);
   add(ui)
  }).inner;
  let picture=if button.is_pointer_button_down_on(){down}else if button.hovered()||button.has_focus(){over}else{on};
  let edge=button.rect.height()*0.4;
  ui.painter().set(behind,stretched(&picture,[12.0,edge],button.rect,if button.enabled(){Color32::WHITE}else{Color32::from_gray(110)}));
  button
 }
 /// The light in front of what a mission wants done, red until it is.
 pub fn light(&self,painter:&egui::Painter,field:Rect,done:bool){
  match self.picture(painter.ctx(),&format!("mod:UI/Game/BaseWindow/e3gui_win_objective_button{}_nos3tc.tga",if done{"_pressed"}else{""})) {
   Some(picture)=>picture.fill(painter,field,Color32::WHITE),
   None=>{painter.circle_filled(field.center(),field.height()*0.3,if done{Color32::GREEN}else{Color32::RED});},
  }
 }
 pub fn push(&self,ui:&mut egui::Ui,text:impl Into<egui::WidgetText>)->egui::Response{self.plate(ui,|ui|ui.button(text))}
 /// The frame of the game around something, behind what is drawn after this.
 pub fn frame(&self,painter:&egui::Painter,field:Rect,scale:f32)->egui::Shape{
  let Some(picture)=self.picture(painter.ctx(),FRAME.0) else{return egui::Shape::rect_filled(field,6.0,Color32::from_rgb(38,84,96))};
  stretched(&picture,[FRAME.1,FRAME.1*scale],field,Color32::WHITE)
 }
 /// A window in the frame of the game, at an edge or a corner of the screen.
 pub fn window<R>(&self,ctx:&egui::Context,title:&str,anchor:(Align2,Vec2),width:f32,scale:f32,add:impl FnOnce(&mut egui::Ui)->R)->R{
  egui::Area::new(egui::Id::new(("window",title))).order(egui::Order::Foreground).anchor(anchor.0,anchor.1).show(ctx,|ui|{
   let behind=ui.painter().add(egui::Shape::Noop);
   let inner=egui::Frame::none().inner_margin(egui::Margin::same(30.0*scale)).show(ui,|ui|{
    ui.set_width(width);
    if !title.is_empty(){ui.label(egui::RichText::new(title).font(bold(12.0*scale)));ui.add_space(6.0*scale);}
    add(ui)
   });
   let frame=self.frame(ui.painter(),inner.response.rect,scale);
   ui.painter().set(behind,frame);
   inner.inner
  }).inner
 }
}
/// A picture on a field of another size, which keeps its corners: how large they are in the picture and on the field.
fn stretched(picture:&Picture,edges:[f32;2],field:Rect,tint:Color32)->egui::Shape{
 let cut=|area:Rect,edge:f32|[[area.left(),area.left()+edge,area.right()-edge,area.right()],[area.top(),area.top()+edge,area.bottom()-edge,area.bottom()]];
 let (source,target)=(cut(picture.used,edges[0]),cut(field,edges[1]));
 let mut mesh=egui::Mesh::with_texture(picture.id());
 for x in 0..3{for y in 0..3 {
  let part=|lines:&[[f32;4];2]|Rect::from_min_max(pos2(lines[0][x],lines[1][y]),pos2(lines[0][x+1],lines[1][y+1]));
  mesh.add_rect_with_uv(part(&target),picture.part(part(&source)),tint);
 }}
 mesh.into()
}
/// What the player did in a window of a mod: which window, by its number and its name, and which part of it.
#[derive(Debug,PartialEq)]
pub struct Told {pub number:usize,pub window:String,pub part:String,pub toggles:bool,pub typed:Option<String>}
/// The parts that can be clicked or written in and where they are, but for those that are hidden with what they lie in.
fn reach<'a>(items:&'a [Item],corner:Pos2,scale:f32,shows:&dyn Fn(&str)->bool,out:&mut Vec<(Rect,&'a Item)>){
 for item in items.iter().filter(|item|shows(&item.id)) {
  let at=corner+item.at*scale;
  if item.kind.contains("button")||item.kind=="textedit"{out.push((Rect::from_min_size(at,item.size*scale),item));}
  reach(&item.inside,at,scale,shows,out);
 }
}
/// Where the upper left corner of something goes that a file puts at a place on a screen of 1024 by 768.
fn beside(screen:Rect,at:Vec2,size:Vec2,scale:f32)->Pos2{
 let along=|from:f32,to:f32,at:f32,size:f32,whole:f32|if at+size/2.0>whole/2.0{to-(whole-at)*scale}else{from+at*scale};
 pos2(along(screen.left(),screen.right(),at.x,size.x,1024.0),along(screen.top(),screen.bottom(),at.y,size.y,HIGH))
}
/// Draws the player's eye to a place on the screen.
pub fn glow(painter:&egui::Painter,place:Rect){
 let beat=(painter.ctx().input(|input|input.time)*6.0).sin()*0.5+0.5;
 painter.rect_stroke(place.expand(2.0),4.0,egui::Stroke::new(3.0f32,Color32::from_rgba_unmultiplied(255,215,60,(80.0+175.0*beat) as u8)));
}

/// Gives all windows the letters and the colours of the game.
pub fn dress(ctx:&egui::Context){
 let mut fonts=egui::FontDefinitions::default();
 // The game is written in Arial. Where that is missing the letters of egui do.
 let folder=std::env::var_os("WINDIR").map(|dir|PathBuf::from(dir).join("Fonts"));
 let mut heavy=fonts.families[&FontFamily::Proportional].clone();
 for (name,file) in [("arial","arial.ttf"),("arial bold","arialbd.ttf"),("arial black","ariblk.ttf")] {
  let Some(bytes)=folder.as_ref().and_then(|dir|std::fs::read(dir.join(file)).ok()) else{continue};
  fonts.font_data.insert(name.into(),egui::FontData::from_owned(bytes));
  if name=="arial"{fonts.families.get_mut(&FontFamily::Proportional).into_iter().for_each(|family|family.insert(0,name.into()));}
  heavy.insert(0,name.into());
  if name=="arial bold"{fonts.families.insert(FontFamily::Name("bold".into()),heavy.clone());}
 }
 fonts.families.entry(FontFamily::Name("bold".into())).or_insert_with(||heavy.clone());
 fonts.families.insert(FontFamily::Name("black".into()),heavy);
 ctx.set_fonts(fonts);
 let mut look=egui::Visuals::dark();
 let (deep,edge,blue)=(Color32::from_rgb(38,84,96),Color32::from_rgb(120,170,180),Color32::from_rgb(20,85,175));
 (look.panel_fill,look.window_fill,look.extreme_bg_color,look.faint_bg_color)=(deep,deep,Color32::from_rgb(18,50,66),Color32::from_rgb(46,96,108));
 look.window_stroke=egui::Stroke::new(1.0f32,edge);
 look.selection.bg_fill=Color32::from_rgb(30,115,215);
 look.selection.stroke=egui::Stroke::new(1.0f32,Color32::WHITE);
 look.override_text_color=Some(Color32::from_rgb(235,242,245));
 for (state,fill,line) in [(&mut look.widgets.inactive,blue,Color32::from_rgb(70,140,215)),(&mut look.widgets.hovered,Color32::from_rgb(35,120,215),Color32::from_rgb(150,205,255)),(&mut look.widgets.active,Color32::from_rgb(12,55,125),Color32::WHITE),(&mut look.widgets.open,blue,edge)] {
  (state.bg_fill,state.weak_bg_fill,state.bg_stroke,state.rounding)=(fill,fill,egui::Stroke::new(1.0f32,line),egui::Rounding::same(2.0));
 }
 // What is said in passing fades towards this, and has to stay readable.
 look.widgets.noninteractive.weak_bg_fill=Color32::from_rgb(130,175,185);
 look.widgets.noninteractive.bg_stroke=egui::Stroke::new(1.0f32,Color32::from_rgb(85,140,150));
 ctx.set_visuals(look);
}

#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn a_window_of_a_mod_can_be_clicked_where_its_buttons_show(){
  let skin=Skin::default();
  let file=r#"<dialog id="Pager" x="0" y="0" width="1024" height="768"><box id="a" x="100" y="100"><togglebutton id="Free" x="10" y="10" width="40" height="20"/></box><box id="b" x="300" y="100"><button id="Off" width="40" height="20"/></box><textedit id="Name" x="10" y="300" width="90" height="20"/></dialog>"#;
  skin.own.borrow_mut().insert("p.xml".into(),read(file,&|_|None,&HashMap::new()).map(Rc::new));
  let mut dialog=scripts::Dialog::default();
  dialog.file="p.xml".into();
  dialog.show("b",false);
  let ctx=egui::Context::default();
  dress(&ctx);
  let frame=|events:Vec<egui::Event>|{
   let input=egui::RawInput{screen_rect:Some(Rect::from_min_size(Pos2::ZERO,vec2(1024.0,768.0))),events,..Default::default()};
   let mut told=Vec::new();
   let _=ctx.run(input,|ctx|{skin.let_go();skin.foreign(ctx,3,&dialog,1.0,&mut told);});
   told
  };
  let click=|x:f32,y:f32|{
   let press=|pressed|egui::Event::PointerButton{pos:pos2(x,y),button:egui::PointerButton::Primary,pressed,modifiers:Default::default()};
   frame(vec![egui::Event::PointerMoved(pos2(x,y))]);
   [vec![press(true)],vec![press(false)]].into_iter().flat_map(&frame).collect::<Vec<_>>()
  };
  frame(Vec::new());
  assert_eq!(click(120.0,120.0),[Told{number:3,window:"Pager".into(),part:"Free".into(),toggles:true,typed:None}]);
  assert_eq!((click(310.0,110.0),click(500.0,500.0)),(Vec::new(),Vec::new()));
  assert_eq!([[120.0,120.0],[310.0,110.0],[500.0,500.0]].map(|[x,y]|skin.holds(pos2(x,y))),[true,false,false]);
  click(20.0,310.0);
  assert_eq!(frame(vec![egui::Event::Text("K".into())]),[Told{number:3,window:"Pager".into(),part:"Name".into(),toggles:false,typed:Some("K".into())}]);
 }
 #[test] fn a_text_stands_where_the_letters_of_the_game_do(){
  let ctx=egui::Context::default();
  dress(&ctx);
  let _=ctx.run(egui::RawInput::default(),|ctx|{
   let painter=ctx.layer_painter(egui::LayerId::background());
   let letters=Type::of("base:fonts/arial_8_bold",1.0,0.0);
   letters.write(&painter,"H",Rect::from_min_size(pos2(100.0,50.0),vec2(80.0,40.0)),Align2::CENTER_TOP,false,4.0,Color32::WHITE);
   let mut drawn=Vec::new();
   ctx.graphics(|all|drawn.extend(all.get(egui::LayerId::background()).into_iter().flat_map(|list|list.all_entries()).filter_map(|shape|if let egui::Shape::Text(text)=&shape.shape{Some(text.galley.mesh_bounds.translate(text.pos.to_vec2()))}else{None})));
   let &[_,letter]=&drawn[..] else{panic!("{drawn:?}")};
   // Six units of the line are free, then the capital has eight.
   assert!((letter.top()-74.0).abs()<2.5&&(letter.bottom()-106.0).abs()<2.5&&(letter.center().x-140.0).abs()<2.0,"{letter:?}");
  });
 }
 #[test] fn a_window_of_a_mod_keeps_to_the_nearer_edge_of_a_wide_screen(){
  let wide=Rect::from_min_size(pos2(0.0,0.0),vec2(1920.0,1080.0));
  let scale=1080.0/HIGH;
  assert_eq!(beside(wide,vec2(624.0,624.0),vec2(400.0,144.0),scale),pos2(1920.0-400.0*scale,1080.0-144.0*scale));
  assert_eq!(beside(wide,vec2(0.0,0.0),vec2(256.0,64.0),scale),pos2(0.0,0.0));
 }
 #[test] fn only_the_part_of_a_picture_that_the_file_names_is_used(){
  let page=read(r#"<page id="p"><staticbitmap id="bar" image="a.dds" imagewidth="390" imageheight="7"/><staticbitmap id="dot" image="a.dds" imagewidth="0"/></page>"#,&|_|None,&HashMap::new()).unwrap();
  assert_eq!(["bar","dot"].map(|id|page.find(id).unwrap().look.cut),[vec2(390.0,7.0),Vec2::splat(4096.0)]);
 }
 #[test] fn a_dialog_is_read_with_its_styles_and_its_faults(){
  let texts=HashMap::from([("id_tip".to_string(),"Hinweis".to_string()),("id_price".to_string(),"Preis".to_string())]);
  let sheet=|file:&str|(file=="mod:styles.xml").then(||r#"<stylesheet><define id="big" font="base:Fonts/arial_12_bold" texthalign="center"/></stylesheet>"#.to_string());
  let dialog=read(r#"<?xml version="1.0" ?><dialog id="d" width="300" height="200"><stylesheet file="mod:styles.xml"/>
   <define id="mine" call="big" textcolor="ff8000:80"/><!-- <button id="old"/> -->/*<button id="off"/>*/
   <box id="left" x="10" y="20" width="100" height="50">/* words */
    <ToggleButton id = "go" x="5" y="6" width="45" height="30" tooltip="ID_TIP"><normal image = "a.dds"/><true image="b.dds" call="mine" text="7"/></ToggleButton>
   </box><box id="right"><button id="go" x="1"/><statictext id="price" text="ID_PRICE" call="mine" texthalign="right"/></box></dialog></odd>"#,&sheet,&texts).unwrap();
  assert_eq!((dialog.size,dialog.inside.len()),(vec2(300.0,200.0),2));
  assert!(dialog.find("old").or(dialog.find("off")).is_none());
  let go=dialog.find("left/go").unwrap();
  assert_eq!((go.tip.as_str(),go.states.len(),go.states[1].1.text.as_str(),go.states[1].1.letters.capital,go.states[1].1.letters.face),("Hinweis",2,"7",12.0,"bold"));
  assert_eq!(go.states[1].1.colour,Color32::from_rgba_unmultiplied(255,128,0,128));
  assert_eq!(dialog.place("left/go"),Some(Rect::from_min_size(pos2(15.0,26.0),vec2(45.0,30.0))));
  assert_eq!(dialog.find("right/go").unwrap().at.x,1.0);
  let names:Vec<String>=["big_fem.dds","big_fem_up.dds","big_male.dds","big_male_up.dds"].map(String::from).into();
  assert_eq!(["mod:p/doctor_m.e4p","mod:p/doctor_upgraded2_f.e4p","mod:p/doctor_upgraded_m.e4p"].map(|who|likeness(&names,who)),[Some(2),Some(1),Some(3)]);
  let price=&dialog.find("price").unwrap().look;
  assert_eq!((price.text.as_str(),price.align.0[0]),("Preis",Align::Max));
 }
}
