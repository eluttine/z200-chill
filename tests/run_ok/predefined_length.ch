M: MODULE
  DCL s CHARS(10) VARYING INIT := "hello";
  DCL t TEXT(20) INIT := "world";
  ASSERT LENGTH(s) = 5;
  ASSERT LENGTH(t) = 5;
  WRITELINE("length ok");
END M;
