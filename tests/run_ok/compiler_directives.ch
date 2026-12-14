<> implementation directive, ignored as required by Z.200 2.6 <>
M: MODULE
  DCL x INT INIT := 1;
  x := x + 1 <> another directive <> + 0;
  ASSERT x = 2;
  WRITELINE("directives ok");
END M;
