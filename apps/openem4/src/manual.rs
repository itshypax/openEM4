//! What the game says about its vehicles, persons and tools: a page for each, in which some words lead to a hint.
use std::{collections::HashMap,path::Path};
use egui::RichText;
use crate::{assets,scripts::strings};

/// A stretch of text, with the hint it leads to if it is one of those words.
type Piece=(String,Option<String>);
struct Page{id:String,title:String,text:String}
#[derive(Default)]
pub struct Manual{pages:Vec<Page>,hints:HashMap<String,String>,
 /// The page the player reads, whether the window is there, and the hint below the page.
 page:usize,open:bool,hint:Option<String>}

/// The texts break lines with a backslash and an n, and words by hand where the windows of the game are narrow.
fn clean(text:&str)->String{
 let text=text.replace("\\n","\n");
 let mut out=String::new();
 let mut rest=text.as_str();
 while let Some(at)=rest.find("- ") {
  let (before,after)=(&rest[..at],&rest[at+2..]);
  let broken=before.ends_with(char::is_alphabetic)&&after.starts_with(char::is_lowercase)&&!["und ","oder ","bzw"].iter().any(|word|after.starts_with(word));
  out+=before;
  if !broken{out+="- ";}
  rest=after;
 }
 (out+rest).trim().to_string()
}
/// `§(2)§{HINT}word§{}§(-1)` is a word that leads to a hint: a colour, the hint, and the end of both.
fn pieces(line:&str)->Vec<Piece>{
 let mut out:Vec<Piece>=Vec::new();
 let mut hint=None;
 for (i,part) in line.split('§').enumerate() {
  let text=match part.chars().next().filter(|_|i>0) {
   Some('{')=>part[1..].split_once('}').map(|(name,text)|{hint=(!name.is_empty()).then(||name.to_lowercase());text}),
   Some('(')=>part.split_once(')').map(|(_,text)|text),
   _=>None,
  }.unwrap_or(part);
  if !text.is_empty(){out.push((text.to_string(),hint.clone()));}
 }
 out
}
impl Manual {
 pub fn load(root:&Path)->Self{
  let texts=|name:&str|[assets::base_data(root),Some(root.to_path_buf())].into_iter().flatten().filter_map(|data|assets::resolve_game_ref(&data,name))
   .filter_map(|file|assets::read_text(&file).ok()).flat_map(|text|strings(&text)).collect::<HashMap<_,_>>();
  let pages=texts("Lang/de/infotexts.xml");
  let mut pages:Vec<Page>=pages.iter().filter_map(|(key,text)|{
   let id=key.strip_prefix("id_purpose_")?;
   Some(Page{id:id.into(),title:pages.get(&format!("id_name_{id}"))?.clone(),text:clean(text)})
  }).collect();
  pages.sort_by_key(|page|page.title.to_lowercase());
  Manual{pages,hints:texts("Lang/de/poi.xml").into_iter().map(|(key,text)|(key,clean(&text))).collect(),..Self::default()}
 }
 /// The page about what the player knows by this name.
 fn find(&self,name:&str)->Option<usize>{
  let name=name.to_lowercase();
  // The second of a kind is called `RTW (2)`.
  let kind=name.split_once(" (").map_or(name.as_str(),|(kind,_)|kind);
  self.pages.iter().position(|page|page.title.to_lowercase()==name||page.id==kind)
 }
 /// The title and the text of the page about something.
 pub fn page(&self,name:&str)->Option<(&str,&str)>{self.find(name).map(|page|(self.pages[page].title.as_str(),self.pages[page].text.as_str()))}
 /// Writes a page. Words that lead to a hint say it under the pointer; the one that was clicked comes back.
 pub fn write(&self,ui:&mut egui::Ui,text:&str)->Option<String>{
  let mut clicked=None;
  for line in text.lines() {
   ui.horizontal_wrapped(|ui|{
    ui.spacing_mut().item_spacing.x=0.0;
    for (text,hint) in pieces(line) {
     let Some((id,hint))=hint.and_then(|id|self.hints.get(&id).cloned().map(|hint|(id,hint))) else{ui.label(text);continue};
     if ui.link(text).on_hover_text(hint).clicked(){clicked=Some(id);}
    }
   });
  }
  clicked
 }
 /// Whether there is a page about something, and opens it.
 pub fn show(&mut self,name:&str){if let Some(page)=self.find(name){(self.page,self.open,self.hint)=(page,true,None);}}
 /// `about` is the name of what is selected, whose page the key opens.
 pub fn draw(&mut self,ctx:&egui::Context,about:Option<&str>){
  if self.pages.is_empty(){return;}
  if ctx.input(|input|input.key_pressed(egui::Key::F6)) {
   self.open=!self.open;
   if let Some(name)=about.filter(|_|self.open){self.show(name);}
  }
  let mut open=self.open;
  egui::Window::new("Handbuch").open(&mut open).default_width(440.0).default_pos([ctx.screen_rect().center().x-220.0,90.0]).show(ctx,|ui|{
   let before=self.page;
   egui::ComboBox::from_id_source("page").width(300.0).height(400.0).selected_text(&self.pages[self.page].title).show_ui(ui,|ui|for (i,page) in self.pages.iter().enumerate(){ui.selectable_value(&mut self.page,i,&page.title);});
   if self.page!=before{self.hint=None;}
   ui.separator();
   egui::ScrollArea::vertical().max_height(ctx.screen_rect().height()*0.6).show(ui,|ui|{
    if let Some(hint)=self.write(ui,&self.pages[self.page].text){self.hint=Some(hint);}
    if let Some(hint)=self.hint.as_ref().and_then(|hint|self.hints.get(hint)) {
     ui.separator();
     let (title,text)=hint.split_once('\n').unwrap_or((hint,""));
     ui.label(RichText::new(title).strong());
     ui.label(text.trim());
    }
   });
  });
  self.open=open;
 }
}
#[cfg(test)]
mod tests {
 use super::*;
 #[test] fn words_of_a_page_lead_to_their_hints(){
  assert_eq!(pieces("Kann §(2)§{POI_A_01}retten§{}§(-1). Ende"),[("Kann ".to_string(),None),("retten".into(),Some("poi_a_01".into())),(". Ende".into(),None)]);
  assert_eq!(clean("Der Rettungstransport- wagen, Feuer- und Rettungswache - klein.\\n \\nB "),"Der Rettungstransportwagen, Feuer- und Rettungswache - klein.\n \nB");
  let page=|id:&str,title:&str|Page{id:id.into(),title:title.into(),text:String::new()};
  let manual=Manual{pages:vec![page("rtw","Rettungswagen (RTW)"),page("diver","Taucher")],..Manual::default()};
  assert_eq!(["RTW (2)","Rettungswagen (RTW)","taucher","KTW (2)"].map(|name|manual.find(name)),[Some(0),Some(0),Some(1),None]);
 }
}
