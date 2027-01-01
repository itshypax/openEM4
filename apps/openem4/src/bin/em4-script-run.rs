//! Loads a map with its scripts, lets them run for a while without a window and says what they did.
use std::{collections::BTreeMap,env,fs,path::Path,time::Instant};
use openem4::{assets,scripts::{Change,Scripts}};

fn main()->Result<(),Box<dyn std::error::Error>>{
 let file=env::args_os().nth(1).ok_or("Usage: em4-script-run <map.e4m> [seconds]")?;
 let seconds:f32=env::args().nth(2).and_then(|s|s.parse().ok()).unwrap_or(30.0);
 let path=Path::new(&file);
 let map=em4_formats::e4m::parse(&fs::read(path)?)?;
 let started=Instant::now();
 let mut scripts=Scripts::load(&assets::data_root(path)?,&map,path);
 println!("{} commands and {} texts loaded in {:.1} s",scripts.commands(),scripts.stage().strings.len(),started.elapsed().as_secs_f32());
 // The city of the campaign, before the mission of this number.
 if let Some(chapter)=env::args().nth(3).and_then(|number|number.parse().ok()){if !scripts.stage().prepare(chapter){return Err("no such chapter".into());}
  let root=assets::data_root(path)?;
  let mut catalog=assets::mission_units(&root,chapter);
  let stage=scripts.stage();
  stage.rated=assets::speeds(&catalog);
  assets::train(&mut catalog,&assets::schools(&root),&stage.freeplay.levels);
  for unit in &catalog{println!("vehicle: {}{} with {:?}, learnt {:?}",unit.name,if stage.freeplay.funds.as_ref().is_some_and(|funds|funds.has(unit)){""}else{", to be bought,"},unit.crew,unit.skills);}
 }
 scripts.start();
 for _ in 0..(seconds*10.0) as usize {
  scripts.update();
  scripts.step(0.1);
  // Nothing drives here, so whatever is sent somewhere is there at once.
  let sent:Vec<u64>=scripts.stage().changes.iter().filter_map(|change|match change{Change::Sent(id)=>Some(*id),_=>None}).collect();
  for id in sent{scripts.stage().arrived(id);}
 }
 let stage=scripts.stage();
 for line in &stage.log{println!("log: {line}");}
 for line in &stage.messages{println!("told the player: {line}");}
 for objective in &stage.objectives{println!("objective: {} ({})",objective.text,if objective.done{"done"}else{"open"});}
 for (text,done,price) in stage.goals(){println!("goal: {text} ({}, {price})",if done{"done"}else{"open"});}
 for incident in &stage.freeplay.incidents{println!("event: {} at {:.0?}",incident.kind,incident.at);}
 if let Some(funds)=&stage.freeplay.funds{println!("budget: {}, learnt before: {:?}",funds.budget,stage.freeplay.levels);}
 let mut changes=BTreeMap::new();
 for change in &stage.changes {
  let kind=match change{Change::Created(_)=>"created",Change::Moved(_)=>"moved",Change::Water=>"waters",Change::Child(_)=>"parts switched",Change::Hidden(_)=>"hidden or shown",Change::Deleted(_)=>"deleted",Change::Sent(_)=>"sent",Change::Ground(_)=>"terrain changed"};
  *changes.entry(kind).or_insert(0)+=1;
 }
 println!("after {seconds} s: {changes:?}");
 for change in &stage.changes {
  let Change::Created(id)=change else{continue};
  let Some(thing)=stage.thing(*id) else{continue};
  println!("created: {} ({}) at {:.0?}, commands {:?}, parts {:?}",thing.name,thing.prototype_name(),thing.position,thing.commands,thing.children);
 }
 let created:Vec<u64>=stage.changes.iter().filter_map(|change|match change{Change::Created(id)=>Some(*id),_=>None}).collect();
 for id in created {
  let offers=scripts.offers(id);
  if let Some(thing)=scripts.stage().thing(id){println!("offered to {} ({}): {}",thing.name,thing.prototype_name(),offers.iter().map(|(name,direct)|format!("{name}{}",if *direct{"!"}else{""})).collect::<Vec<_>>().join(" "));}
 }
 if let Some(outcome)=&scripts.outcome{println!("outcome: {}{}",if outcome.won{"won"}else{"lost: "},outcome.reason);}
 for problem in &scripts.problems{println!("problem: {problem}");}
 println!("{} names the game does not offer yet: {}",scripts.unknown().len(),scripts.unknown().iter().cloned().collect::<Vec<_>>().join(" "));
 Ok(())
}
