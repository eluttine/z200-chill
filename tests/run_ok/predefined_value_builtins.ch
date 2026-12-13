M: MODULE
  DCL a INT INIT := -5;
  DCL b FLOAT INIT := -2.5;
  DCL c CHAR INIT := 'A';
  DCL d BOOL INIT := TRUE;
  ASSERT ABS(a) = 5;
  ASSERT ABS(b) = 2.5;
  ASSERT PRED(c) = '@';
  ASSERT SUCC(c) = 'B';
  ASSERT NUM(c) = 65;
  ASSERT NUM(d) = 1;
  ASSERT NUM(3) = 3;
  WRITELINE("builtins ok");
END M;
