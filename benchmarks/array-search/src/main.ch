M: MODULE
  SYN max_n = 1000000;

  DCL values ARRAY (1:max_n) LONG_INT;
  DCL line CHARS;
  DCL n INT;
  DCL i INT;
  DCL low INT;
  DCL high INT;
  DCL mid INT;
  DCL found INT;
  DCL target LONG_INT;
  DCL sum LONG_INT INIT := 0;
  DCL output TEXT(64);

  line := READLINE();
  READTEXT(line, "%C", n);

  DO FOR i := 1 TO n;
    values(i) := LONG_INT(i) * 2;
  OD;

  DO FOR i := 1 TO n;
    target := LONG_INT(i) * 2 + LONG_INT(i MOD 2);
    low := 1;
    high := n;
    found := 0;
    DO WHILE low <= high;
      mid := (low + high) / 2;
      IF values(mid) = target THEN
        found := mid;
        EXIT;
      ELSE
        IF values(mid) < target THEN
          low := mid + 1;
        ELSE
          high := mid - 1;
        FI;
      FI;
    OD;
    sum := sum + LONG_INT(found);
  OD;

  WRITETEXT(output, "%C", sum);
  WRITELINE(output);
END M;
