//! What a script says, as a tree.

/// A name with the scopes it is looked up in, as in `Game::GetTime`.
pub type Name=Vec<String>;

#[derive(Debug,Clone,PartialEq)]
pub struct Type {pub name:Name,pub pointers:u8,pub reference:bool}

#[derive(Debug,Clone,PartialEq)]
pub enum Init {
 None,
 /// `= value`
 Value(Expr),
 /// `(a, b)`: the arguments of a constructor.
 Call(Vec<Expr>),
 /// `= {a, b}`
 List(Vec<Expr>),
}

#[derive(Debug,Clone,PartialEq)]
pub struct Variable {
 pub ty:Type,
 /// Empty for a parameter without a name.
 pub name:String,
 /// One entry per `[]`, with the size where it is written.
 pub dims:Vec<Option<Expr>>,
 pub init:Init,
}

#[derive(Debug,Clone,PartialEq)]
pub struct Function {
 /// None for constructors and destructors.
 pub ret:Option<Type>,
 pub name:String,
 pub params:Vec<Variable>,
 /// What a constructor passes on before its body: `: Base(a), member(b)`.
 pub inits:Vec<(Name,Vec<Expr>)>,
 /// None for a declaration without a body.
 pub body:Option<Vec<Stmt>>,
 pub line:u32,
}

#[derive(Debug,Clone,PartialEq)]
pub struct Class {
 pub name:String,
 pub base:Option<Name>,
 pub items:Vec<Item>,
 /// Written as `object`: the game creates one object of the class by itself.
 pub object:bool,
}

#[derive(Debug,Clone,PartialEq)]
pub enum Item {
 Namespace(String,Vec<Item>),
 Class(Class),
 /// The names of an enumeration with the values written for them.
 Enum(Option<String>,Vec<(String,Option<Expr>)>),
 Function(Function),
 Variables(Vec<Variable>),
 /// A statement outside of any function, which runs when the script is loaded.
 Statement(Stmt),
}

#[derive(Debug,Clone,PartialEq)]
pub enum Stmt {
 Block(Vec<Stmt>),
 Variables(Vec<Variable>),
 Expr(Expr),
 If(Expr,Box<Stmt>,Option<Box<Stmt>>),
 While(Expr,Box<Stmt>),
 DoWhile(Box<Stmt>,Expr),
 For(Option<Box<Stmt>>,Option<Expr>,Option<Expr>,Box<Stmt>),
 /// The statements of a switch in order; a label is `Some(value)` for `case` and `None` for `default`.
 Switch(Expr,Vec<(Vec<Option<Expr>>,Vec<Stmt>)>),
 Return(Option<Expr>),
 Break,
 Continue,
 /// The body and what runs if it fails.
 Try(Vec<Stmt>,Vec<Stmt>),
 /// Stands for the body of a function that could not be read, with the reason. The game reads
 /// a function only when it is called, so scripts ship with functions that never could run.
 Broken(String),
 Empty,
}

#[derive(Debug,Clone,PartialEq)]
pub enum Expr {
 Int(i64),
 Float(f64),
 Text(String),
 Name(Name),
 Unary(&'static str,Box<Expr>),
 /// `x++` and `x--`
 Postfix(&'static str,Box<Expr>),
 Binary(&'static str,Box<Expr>,Box<Expr>),
 /// `=` and the operators that also compute, such as `+=`.
 Assign(&'static str,Box<Expr>,Box<Expr>),
 Ternary(Box<Expr>,Box<Expr>,Box<Expr>),
 Call(Box<Expr>,Vec<Expr>),
 /// `a.b` and `a->b`, which mean the same to a script.
 Member(Box<Expr>,String),
 Index(Box<Expr>,Box<Expr>),
 Cast(Type,Box<Expr>),
 /// `new T(args)`; an array `new T[n]` has its size as the only argument and `array` set.
 New{ty:Type,args:Vec<Expr>,array:bool},
 Delete(Box<Expr>),
}
