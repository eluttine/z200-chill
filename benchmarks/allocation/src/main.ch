M: MODULE
  DCL line CHARS;
  DCL n INT;
  DCL i INT;
  DCL value INT INIT := 0;
  DCL p REF CHARS(16);

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    p := ALLOCATE(CHARS(16), "abc");
    ASSERT p-> = "abc";
    value := value + 1;
    TERMINATE(p);
  OD;

  ASSERT value = n;
  WRITELINE("allocation ok");
END M;
