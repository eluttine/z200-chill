M: MODULE
  DCL e EVENT(8);
  DCL b BUFFER(4) INT;
  ASSERT LENGTH(e) = 8;
  ASSERT LENGTH(b) = 4;
  WRITELINE("length event buffer ok");
END M;
