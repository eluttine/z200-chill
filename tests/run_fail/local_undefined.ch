M: MODULE
  NEWMODE S = STRUCT(x INT);
  BEGIN
    DCL s S;
    DCL n INT;
    n := s.x;
  END;
END M;
