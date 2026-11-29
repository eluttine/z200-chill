M: MODULE
  SYN Length = 5;
  SYN Double = 2 * Length;
  SYN Explicit INT = 3;
  DCL a ARRAY(1:Length) INT;
  DCL x INT;
  x := Double + Explicit;
  ASSERT x = 13;
  a(Length) := 7;
  ASSERT a(5) = 7;
END M;
