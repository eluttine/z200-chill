M: MODULE
  SYN slots = 1024;
  NEWMODE Cell = STRUCT (value INT, weight LONG_INT);

  DCL cells ARRAY (1:slots) Cell;
  DCL line CHARS;
  DCL n INT;
  DCL i INT;
  DCL slot INT;
  DCL sum LONG_INT INIT := 0;
  DCL output TEXT(64);

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    slot := (i MOD slots) + 1;
    cells(slot).value := i;
    cells(slot).weight := LONG_INT(i) * 3;
  OD;

  DO FOR i := 1 TO slots;
    sum := sum + LONG_INT(cells(i).value) + cells(i).weight;
  OD;

  WRITETEXT(output, "%C", sum);
  WRITELINE(output);
END M;
