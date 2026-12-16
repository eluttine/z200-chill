M: MODULE
  DCL b BOOL INIT := FALSE;
  DCL x INT INIT := 10;
  DCL s CHARS(10) VARYING INIT := "a";

  b OR:= TRUE;
  ASSERT b;
  b XOR:= TRUE;
  ASSERT NOT b;
  b := TRUE;
  b AND:= FALSE;
  ASSERT NOT b;

  x MOD:= 3;
  ASSERT x = 1;
  x := 2;
  x **:= 5;
  ASSERT x = 32;
  x := 7;
  x REM:= 4;
  ASSERT x = 3;

  s //:= "b";
  ASSERT s = "ab";

  WRITELINE("compound ok");
END M;
