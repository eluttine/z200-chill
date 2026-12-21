M: MODULE
  NEWMODE V = STRUCT(
    tag INT,
    CASE tag OF
      (1): a INT,
      (2): b LONG_INT, c INT,
      ELSE d CHAR
    ESAC
  );
  NEWMODE TL = STRUCT(
    CASE OF
      (1): x INT,
      (2): y CHAR
    ESAC
  );
  NEWMODE Fixed = STRUCT(a INT, b CHAR);

  DCL v V;
  DCL tl TL;
  DCL f Fixed;

  v := [1, 42];
  ASSERT v.tag = 1 AND v.a = 42;
  v := [2, 10000000000, 7];
  ASSERT v.tag = 2 AND v.b = 10000000000 AND v.c = 7;
  v := [3, 'Z'];
  ASSERT v.tag = 3 AND v.d = 'Z';

  v := [.tag: 1, .a: 9];
  ASSERT v.tag = 1 AND v.a = 9;
  v := [.tag: 2, .b: 55, .c: 66];
  ASSERT v.b = 55 AND v.c = 66;
  v := [.d: 'Q', .tag: 7];
  ASSERT v.tag = 7 AND v.d = 'Q';

  tl := [.x: 11];
  ASSERT tl.x = 11;
  tl := [.y: 'C'];
  ASSERT tl.y = 'C';

  f := [.a: 5, .b: 'K'];
  ASSERT f.a = 5 AND f.b = 'K';

  WRITELINE("variant tuples ok");
END M;
